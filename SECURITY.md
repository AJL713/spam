# Security

spam is a hobby project for a game handheld, with no warranty.

## Reporting a problem

If you find something that could expose a user's passwords, accounts or network, please
report it privately: open the repository's **Security** tab and choose **Report a
vulnerability**. Do not open a public issue for it.

Ordinary bugs go in [Issues](https://github.com/AJL713/spam/issues).

## What to know as a user

- `Config/retroachievements.toml` and `Config/wifi.conf` on your card hold passwords in
  plain text. Do not share them or a full copy of your card.
- Logs in the `Logs` folder can name your Wi-Fi network and Bluetooth headsets. Read a
  log before you attach it to an issue.
- BaseOS allows SSH with a well-known password. Use the handheld on networks you trust.
- Only install builds from this repository's Releases page.
