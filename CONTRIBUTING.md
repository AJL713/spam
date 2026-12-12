# Contributing to spam

Pull requests are welcome.

## What you need

- [Rust](https://rustup.rs). The version is pinned in `rust-toolchain.toml` and
  installs itself the first time you run `cargo`.
- [Task](https://taskfile.dev), a command runner. `task --list` shows every command.
- [Docker](https://www.docker.com), only for device builds. It provides an ARM64
  Linux environment that matches the handheld.

## Everyday commands

| Command | What it does |
| --- | --- |
| `task run` | Run spam in a window on your computer |
| `task fmt` | Format the code |
| `task lint` | Clippy, with warnings treated as errors |
| `task test` | The whole test suite |
| `task test:one FILTER=name` | Only the tests matching `name` |
| `task test:card` | Tests for the shell scripts that ship on the SD card |
| `task dist:device` | Build the SD card tree for the handheld |

`task core` builds the emulator cores for your computer. Without them, spam runs
a test pattern instead of a game.

## Rules for changes

1. **One change per pull request**, with a description of what and why.
2. **Tests come with the change.** Hardware is reached through traits with fakes
   (see `crates/slot/src/wifi/fake.rs`), so most behaviour is testable off-device.
3. **`task fmt:check`, `task lint`, `task lint:device` and `task test` must pass.**
   CI runs the lint steps on every pull request.
4. **New features go in their own crate** with a small hook into the core. This
   keeps merges from slot cheap. See [ARCHITECTURE.md](ARCHITECTURE.md).
5. **Do not rename existing slot crates, files or identifiers** without a strong
   reason. Renames make every later merge from slot harder.
6. **Say what you tested on real hardware**, and on which device.

## Merging from slot

`upstream` is the remote for `https://github.com/slot-cfw/slot`. spam merges
from it at slot's release tags only, in a dedicated pull request.

## Licensing

Contributions are accepted under GPL-3.0-or-later. Code copied from another
project must have a compatible license, keep its copyright notices, and add its
license text to `licenses/`.
