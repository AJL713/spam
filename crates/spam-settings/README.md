# spam settings menus

spam adds four things to slot's settings menu. They follow the existing pages: up and down
to move, left and right to change a value, A to open or toggle, B to go back.

| Where | Row | What it does | Stored in |
| --- | --- | --- | --- |
| System | Bluetooth Audio | Switch, and Headsets: a list like the Wi-Fi networks, with paired headsets, found headsets and Search for Headsets. In a game, Settings > Bluetooth has the switch, Sound Output (shows the headset name or Speaker; A switches between them) and Pair New Headset (A searches and pairs the headset in pairing mode) | `Config/spam.conf` (`bluetooth=off`), BlueZ pairings |
| System | Sleep | Deep Sleep, Power Off After, Wake on Lid Open, CPU Scaling | `Config/power.conf` |
| System | Boot Logo | Slot, twenty spam logos, or Custom when `Config/bootlogo.bmp` exists. A opens a full-screen preview | `Config/spam.conf` (`boot_logo=`) |
| System | Boot Logo Mode | Fixed, Random, Random Favorites | `Config/spam.conf` (`boot_logo_mode=`, `boot_logo_favorites=`) |
| Shelf | Wallpaper (slot's row) | spam adds seven wallpapers to its list: `wallpaper.rs` copies `System/wallpapers/*.png` into `Wallpapers` once each. A deleted one stays deleted; a later release can add more. Source: `assets-src/wallpapers.py` | `Config/spam.conf` (`wallpapers_given=`) |
| Tools | RetroAchievements | Switch, Username, Password, Status | `Config/retroachievements.toml` |
| Tools | RetroAchievements | View Achievements | reads `Saves/RetroAchievements` |
| Tools | RetroAchievements | Sync Before Sleep | `Config/power.conf` (`sync_before_sleep`) |
| Tools | RetroAchievements | Progress on Shelf | `Config/spam.conf` (`ra_shelf_progress`) |

The code lives in `crates/spam-settings` (the files), `crates/slot/src/spam_menu.rs` (the
rows) and `crates/slot-achievements/src/account.rs` (the account file). slot's own menu
code only forwards the new rows there.

## Things to know

- **Pairing.** Put the headset in pairing mode, open Headsets and press A on Search for
  Headsets. After about 15 seconds the audio devices found are listed: A pairs the one
  under the pointer. On a paired headset A connects or disconnects it, and X twice forgets
  it. With nothing paired the search starts as the list opens. The search is classic
  Bluetooth only and lists only devices BlueZ gives an audio icon.
- **Pairings are saved only while the adapter is pairable.** `btaudio.sh` runs
  `bluetoothctl pairable on` first. Without it the pairing works until bluetoothd next
  restarts (deep sleep, power-on) and then is gone.
- **Bluetooth log.** `Logs/btaudio.log` on the card records every scan, pairing, connect
  and route change with what bluetoothctl said, for when a headset will not pair.
  Each start begins with `=== boot`. `services ready` means the radio came up. `start failed
  at radio`, `bluetoothd` or `adapter` names the step that did not, followed by the state of
  every part, what `rtk_hciattach` printed and the kernel's radio messages.
- **Boot logo.** Left and right on the row change the logo. A opens a preview that shows
  the whole screen as the next power-on will: left and right browse, A uses the logo on
  screen, X stars it as a favorite, Y hides the bar, B goes back and changes nothing. The
  logo is written to the boot partition a moment after it is chosen, so the next power-on
  shows it. The list runs: your own logo, Spam, Slot, the dark logos, then the two that
  light the whole screen.
- **Boot Logo Mode.** Fixed keeps the chosen logo. Random shows a different logo at every
  power-on, and Random Favorites does the same among the starred ones (among all of them
  while none is starred). The next logo is chosen and written as slot starts, so it is in
  place however the handheld is turned off. `Config/spam.conf` holds `boot_logo_mode=` and
  `boot_logo_favorites=`.
- **Adding a shipped logo.** Each one is a small 24-bit bmp in `card/System/bootlogos`, a
  wordmark on one plain colour with that colour in its top-left pixel. slot centres it on a
  panel-sized fill of that colour, so one file suits every screen. Name the file after a new
  `BootLogo` variant's key and add the variant to the `NAMES` table in `src/logo.rs`. Keep the
  letters on the line slot's rest on: 37 px below the middle of the file's height.
- **Power Off After.** Lid Setting follows the Lid Power Off row. The longer waits only make
  sense with Deep Sleep on.
- **CPU Scaling and RetroAchievements** are read when slot starts. Restart after a change.
  The Status row says Restart to Apply until then.
- **RetroAchievements is softcore only.** There is no hardcore switch because the achievements
  port does not support hardcore mode.
- A custom logo uploaded from the web page after a logo was picked in the menu needs
  Boot Logo set to Custom.

- **One volume.** While a headset plays, slot sends the full signal and the volume buttons
  move the headset's own volume (AVRCP absolute volume, through BlueALSA's mixer). A
  headset that does not take a volume keeps the old behaviour, where slot scales the
  sound. `sh /mnt/sdcard/System/btaudio.sh status` says which one is in use, and
  `bluetooth_volume=software` in `Config/spam.conf` forces the old behaviour.
- **Paired means trusted.** `btaudio.sh pair` trusts a headset only after BlueZ reports it
  paired, and a headset counts as paired when its BlueZ file says `Trusted=true`. A pairing
  that fails is removed, so it is not listed and nothing reconnects to it. The background
  reconnect also waits while a search or pairing runs.

- **View Achievements** lists every game whose achievements are downloaded to the card,
  with earned over total. A opens a game: each achievement is Earned, To Upload (earned
  offline, not yet sent) or Locked, and the note under the list gives its points. How a locked one is earned
  can spoil the game, so it is hidden until A is pressed, for as long as that game stays
  open. It
  reads the files on the card, so it works offline. Hold up or down to keep scrolling. Left and
  right jump to the next letter in the games list and a page at a time inside a game.
- **Sync Before Sleep** (on by default). slot turns Wi-Fi off when the lid closes, which
  used to cut every sync short. With this on, a lid that closes while achievements are
  still being sent or downloaded keeps Wi-Fi up and holds the sleep back: slot keeps the
  file `/run/spam-sync.busy`, and `sleep.sh` and `lid.sh` wait while it exists. The wait
  ends when the sync does, after 45 seconds without a Wi-Fi connection, or after 10
  minutes. It never starts with Wi-Fi off or no saved network.
- **Progress on Shelf** (on by default) prints earned over total, such as `12/75`, under
  the selected game once its achievements are downloaded. No number means not downloaded
  yet. It is separate from slot's Show Titles: with both on the line reads `TITLE  12/75`.

## Test on the device

1. Settings, System: Bluetooth Audio, Sleep and Boot Logo are listed. Tools lists
   RetroAchievements.
2. Boot Logo: pick Slot, wait three seconds, power off and on. The slot logo shows. Then
   press A on Boot Logo, browse to Sunset, press A, wait three seconds, power off and on.
   The Sunset logo shows with no box around it.
3. Sleep: turn Deep Sleep off, then check `Config/power.conf` holds `suspend=off`. Turn it
   back on and the line is gone.
4. Bluetooth Audio: with the headset already paired, Headset shows its name. Turn the
   switch off and sound returns to the speaker within ten seconds. Turn it on and the
   headset reconnects.
5. Open Headsets, forget the headset (X twice), then Search for Headsets with the headset
   in pairing mode. Pair it from the list and play a game to hear it. In the game, the
   menu button's Settings > Bluetooth shows the switch and the headset's name.
6. RetroAchievements: Status shows Signed In with the existing account. Change Username,
   see Restart to Apply, then set it back.
7. Achievements: open View Achievements, check a game you have played shows the right
   count, and open it. On the shelf the same count sits under that game. Turn Progress on
   Shelf off and it goes.
8. Sync Before Sleep: on the shelf with Wi-Fi connected and Status showing Syncing, close
   the lid. Open it a few minutes later: the percentage has moved on. `Logs/ags-shutdown-trace.log`
   has a line `stayed awake NNs for RetroAchievements`.
9. Wallpapers: after the first start of the new build, `Logs/slot.log` has
   `spam: wallpapers added:` and Settings > Shelf > Wallpaper lists the seven Spam ones.
   Pick each and check the shelf text reads well. Delete one from `Wallpapers`, restart,
   and it stays gone.
