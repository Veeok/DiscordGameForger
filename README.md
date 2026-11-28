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
2. Wait for the detectable games list to load. The list is cached under `cache\`
   for one hour and refreshed with a conditional request; the status bar shows
   whether it was downloaded, came from the cache, or is being shown offline.
3. Search for the game you want (Ctrl+F focuses the search box) and select it with
   the mouse or the Up/Down arrow keys.
4. The details panel names the executable that will be launched and its arguments
   ("Will launch: hl2tf.exe -game tf") and marks the other Windows entries the
   launcher skips, so you can see why a Start is refused before pressing it.
5. Click **Start** (or press Enter). A placeholder process starts under that game's
   executable name.
6. Running spoofs are listed with their elapsed time and a **Stop** button per row.
   Click the row's Stop, the top-bar Stop for the selected row, or press Delete.
7. Keep it running for as long as Discord needs to see the game, then stop it (or
   close the app).

The bottom panel switches between **Details** and **Log** tabs. Both are read-only
text you can select and copy. The status bar shows the latest message (errors,
starts, stops) on the left and the game-list source on the right, with an
"Update available: <version>" link when a new release exists. The source and the
link always stay visible; a long message is cut off with "…" and its full text
appears in a tooltip. Esc clears the search box.

Keyboard: Ctrl+F focuses the search box, Up/Down move the game selection, Enter
starts it, Delete stops the selected running row, Esc clears the search. Up/Down,
Enter and Delete only act on the lists while the search box (or nothing) has the
keyboard; while the Details or Log pane has focus they keep their normal caret,
selection and scrolling keys, and Delete edits the search text instead of
stopping a spoof. Disabled Start/Stop buttons explain why in a tooltip, and an
enabled Start/Stop tooltip names its key.

**Auto-stop after 20 min** stops every spoofed process 20 minutes after the
option was enabled (a spoof already older than 20 minutes is not killed the
moment the option is switched on, but still stops 20 minutes later).

## Features

- Games list downloaded from Discord's public detectable-applications endpoint,
  cached on disk for one hour and re-validated with the stored ETag; a network
  failure falls back to the cache, and a failed load offers Retry.
- Instant case-insensitive search over game names and their Discord aliases.
- Start and stop placeholders for any detectable game with a valid Windows
  executable; multiple games can run at once, and duplicate starts are rejected.
- Per-row Stop in the running list; rows are tracked by game id, so stopping
  after another spoof exited still stops the selected game.
- Keyboard shortcuts: Ctrl+F, Up/Down, Enter, Delete, Esc, scoped to the lists so
  the Details and Log panes keep their caret and selection keys.
- Elapsed time per spoofed process, hours beyond 24 included.
- Details show the launch command line and flag every skipped or rejected
  executable entry; a selectable, copyable log panel.
- Auto-stop after 20 minutes, counted from when it is enabled.
- Status-bar notices for every refusal, failure and spoof event.
- Non-modal update check against GitHub releases, shown as a status-bar link.
- Log file on disk (the previous run is kept as `forger.prev.log`) plus the
  in-app log panel.
- Single instance: launching a second copy focuses the running window instead.
- Spoofed processes are killed when the app exits, including after a crash.
- Resizable window, minimum 640x420; the games panel narrows with the window so
  the top bar never overlaps.

## Where files go

The app keeps its data next to the executable and needs write access there:

```
<folder containing DiscordGameForger.exe>\
  bin\
    forger-stub.exe          extracted placeholder used for every spoof
    games\                   copy of the stub renamed to the game's executable name
    games\by-id\<game id>\   one folder per game for `>` executable entries
  cache\
    detectable.json          cached game list
    detectable.etag          stored ETag for the conditional refresh
  logs\
    forger.log               current log
    forger.prev.log          log of the previous run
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
- The update check compares versions properly and shows a status-bar
  "Update available: <version>" link instead of a modal box.
- Games whose executable entries start with `>` (for example `>hl2.exe`) are supported;
  those placeholders are launched with the entry's arguments in a per-game folder.
  Plain entries also carry their arguments onto the command line.
- Executable paths are validated more carefully (reserved device names, control
  characters, `..` segments, over-long segments), and the first valid executable of a
  game is used instead of dropping the whole game.
- The list is sorted deterministically, ignoring case, instead of relying on culture
  comparison.
- Unwritable install folders fall back to `%LOCALAPPDATA%`, and a log file is always
  written.
- Game names are trimmed; missing executable lists no longer break loading.
- Start failures are reported in the status bar (with the full text in a tooltip)
  instead of a dialog; only "No Valid Game Path" still opens a prompt.
- Updated UI strings and the slow-search warning removed; the list is virtualized so
  search stays responsive.

## Behaviour notes

- Only one copy runs at a time. A second launch finds the mutex taken, focuses the
  running window (restoring it if minimized) and exits. If the mutex cannot be
  taken, the app starts anyway with a warning.
- The game list lives in `cache\detectable.json`. A cache younger than one hour is
  used without any request; an older cache is re-validated with the stored ETag
  (`304` keeps the cache, `200` replaces it). If the network fails, the cache is
  shown with an offline notice; a cache that no longer parses is deleted.
- The placeholder window is dark, says "Spoofing \<game\> for Discord" and how to
  stop it, and opens without taking focus (it never activates).
- Discord launch arguments from the selected executable entry (for example
  `-game tf`) are passed to the placeholder for plain and `>` entries alike.
- Search matches game names and Discord's aliases for them.
- Auto-stop counts each spoof's 20 minutes from when the option is enabled, not
  from when the spoof started, so enabling it never kills anything instantly.
- Status-bar notices are static: only an informational notice (started, stopped)
  clears itself after a few seconds, and only then does the window wake up for
  periodic frames. Warnings and errors stay until the next event replaces them.
- A failed game-list load, or a successful Retry after it, replaces the error
  notice with the result instead of leaving the old failure on screen.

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
