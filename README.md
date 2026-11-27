# Discord Game Forger

A Windows desktop app that runs a placeholder process under a Discord-detectable
game's executable name, so the Discord client shows `Playing <game>` without the
game being installed or launched.

It is a Rust port of [devAxri/Discord-Game-Spoofer](https://github.com/devAxri/Discord-Game-Spoofer).

## Download

Grab the latest `DiscordGameForger-<version>-x86_64-windows.zip` from the Releases
page, extract it anywhere, and run `DiscordGameForger.exe`. No installer is used.

`SHA256SUMS.txt` sits next to the archive; the archive contains a second
`SHA256SUMS.txt` with the hash of the executable.

## Usage

1. Open `DiscordGameForger.exe`. Discord does not have to be running first, but the
   spoofed process only matters while Discord is running.
2. Wait for the detectable games list to load (it is downloaded from Discord on every
   start).
3. Search for the game you want.
4. Select it in the list. The details panel shows the executable path(s) that will be
   spoofed.
5. Click **Start**. A placeholder process starts under that game's executable name.
6. Keep it running for as long as Discord needs to see the game.
7. Click **Stop** (or close the app) when you are done.

Running spoofs are listed with their elapsed time. **Toggle Log** switches the bottom
panel between executable details and the application log. **Auto Stop after 20min**
stops every spoofed process after 20 minutes.

## Features

- Games list downloaded from Discord's public detectable-applications endpoint.
- Instant case-insensitive search over the list.
- Start and stop placeholders for any detectable game with a valid Windows
  executable; multiple games can run at once, and duplicate starts are rejected.
- Elapsed time per spoofed process, hours beyond 24 included.
- Executable details for the selected game.
- Optional auto-stop after 20 minutes.
- Non-modal update check against GitHub releases.
- Log file on disk plus an in-app log panel.
- Spoofed processes are killed when the app exits, including after a crash.

## Where files go

The app keeps its data next to the executable and needs write access there:

```
<folder containing DiscordGameForger.exe>\
  bin\
    forger-stub.exe          extracted placeholder used for every spoof
    games\                   copy of the stub renamed to the game's executable name
  logs\
    forger.log
```

If that folder is not writable, the same layout is created under
`%LOCALAPPDATA%\DiscordGameForger\` instead and the fallback is written to the log.

## Differences from the original C# Discord Game Spoofer

- The placeholder executable is built into the app; there is no separate `blank.exe`
  to download, ship, or lose.
- Spoofed processes are tied to a Windows job object, so they die with the app instead
  of being orphaned when it is closed or crashes.
- **Auto Stop after 20min** actually works.
- Elapsed time keeps counting past 24 hours instead of wrapping back to `00:00:00`.
- The update check compares versions properly and shows a small non-modal `(update)`
  marker instead of a modal box.
- Games whose executable entries start with `>` (for example `>hl2.exe`) are supported;
  those placeholders are launched with the entry's arguments in a per-game folder.
- Executable paths are validated more carefully (reserved device names, control
  characters, `..` segments, over-long segments), and the first valid executable of a
  game is used instead of dropping the whole game.
- The list is sorted deterministically, ignoring case, instead of relying on culture
  comparison.
- Unwritable install folders fall back to `%LOCALAPPDATA%`, and a log file is always
  written.
- Game names are trimmed; missing executable lists no longer break loading.
- Start failures show a dialog and are logged instead of crashing the app.
- Updated UI strings and the slow-search warning removed; the list is virtualized so
  search stays responsive.

## Build from source

Requires Windows and the MSVC toolchain.

- Rust 1.93.1, pinned by `rust-toolchain.toml` (rustup installs it automatically).
- Node.js for the gate runner.
- .NET 8 SDK only if you need to regenerate the golden oracle files.

```
cargo build --release
```

This builds all three crates. `crates/forger-app/build.rs` compiles `forger-stub` a
second time with the size-optimized `stub` profile and embeds the resulting executable
in `DiscordGameForger.exe`. The output is `target\release\DiscordGameForger.exe`.

Repository gates:

```
node tools/gate.mjs fmt          # cargo fmt --all --check
node tools/gate.mjs clippy       # cargo clippy --workspace --all-targets --locked -D warnings
node tools/gate.mjs test         # cargo test --workspace --locked
node tools/gate.mjs golden-full  # full 25k-game dataset against the C# oracle
node tools/gate.mjs release      # release build, size, CRT and embedded-stub checks
```

Packaging (release archive under `dist\`):

```
pwsh tools/package.ps1
```

Golden oracle regeneration, after changing the catalog fixture or the C# reference
logic:

```
python -I tools/make_fixture.py <full-detectable.json> tests/fixtures/detectable_sample.json
dotnet run --project tools/golden-oracle -- tests/fixtures/detectable_sample.json tests/fixtures/golden
```

`golden-full` reads a local, git-ignored copy of the full catalog and its oracle output
from `tests/fixtures/full` (override with `DGF_FULL_SNAPSHOT` / `DGF_FULL_GOLDEN_DIR`).
To create or refresh it:

```
curl -A DiscordGameForger -o tests/fixtures/full/detectable.json https://discord.com/api/v10/applications/detectable
dotnet run --project tools/golden-oracle -- tests/fixtures/full/detectable.json tests/fixtures/full/golden
```

## Project layout

Three crates in one Cargo workspace:

- `crates/forger-core` — all logic and Windows process handling, GUI-free and unit
  tested: catalog, search, spoof-path validation, stub installation, supervisor, HTTP,
  update check, data folders, logging.
- `crates/forger-app` — the eframe/egui desktop app; `build.rs` builds and embeds the
  stub and embeds the icon, version info and manifest.
- `crates/forger-stub` — the tiny Win32 window launched under a game's executable name.

Other directories: `tests/fixtures` (sample catalog and C#-generated goldens),
`tools` (gate runner, fixture builder, C# golden oracle, packaging script),
`docs/superpowers/plans` (implementation plan).

## Risks and notices

- This project is not affiliated with Discord.
- Discord's Terms of Service prohibit unauthorized software that modifies the services.
  Community reports since 2026 describe "Inauthentic Quest Completion" strikes and
  executable fingerprinting, so quest completion may not work and accounts may be
  penalized. Use at your own risk.
- Antivirus tools may flag a program that copies and launches renamed executables.
- Discord's brand guidelines restrict use of "Discord" in product names.
- This is a port of `devAxri/Discord-Game-Spoofer`, whose repository has no license
  file. Do not redistribute this project or its binaries without the original author's
  permission.
