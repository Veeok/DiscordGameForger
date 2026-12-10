# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Every update gets a version, chosen by how much it changes:

- Small change: a snapshot, a fourth number on the current version (`0.1.0.1`,
  `0.1.0.2`, ...). Cargo stores it as build metadata (`0.1.0+1`).
- Fix or minor behaviour change: patch (`0.1.1`), which resets the snapshot number.
- New feature: minor (`0.2.0`).
- Major or breaking change: major (`1.0.0`).

## [Unreleased]

### Added

- Single instance: launching a second copy focuses the running window (restoring it
  if minimized) instead of starting a second app.
- Game list cache: the catalog is stored under `cache\detectable.json`, reused
  without a request for one hour, re-validated with the stored ETag, and shown
  offline when the refresh fails. The status bar shows where the list came from,
  and a failed load offers a Retry button instead of a dialog.
- Search now matches Discord's aliases for a game as well as its name.
- Status bar: every refusal, failure and spoof event (started, stopped, exited,
  offline) is shown as a notice with its error text, not only in the log; the
  right side shows the game-list source and an "Update available" link.
- Keyboard control: Ctrl+F focuses the search box, Up/Down move the game
  selection, Enter starts it, Delete stops the selected running row, Esc clears
  the search.
- The placeholder window states what it is spoofing ("Spoofing \<game\> for
  Discord"), is painted dark, and opens without stealing focus.
- Discord launch arguments are passed to the placeholder for plain executable
  entries too (for example Team Fortress 2's `-game tf`).
- Dark title bar on Windows, via DWM.
- CJK/Hangul fallback fonts are loaded on demand so Chinese, Japanese and Korean
  game names render.

### Changed

- Overhauled UI: resizable window (minimum 640×420), a games panel with a count
  header, a running table with Game/Time/Stop columns and a per-row Stop button,
  Details and Log tabs instead of the log toggle, empty states and a loading
  spinner, selectable and copyable log text, tooltips for truncated names.
- Keyboard keys that drive the lists (Up/Down, Enter, Delete) only act while the
  search box or nothing has keyboard focus; the Details and Log panes keep their
  caret, selection and scrolling keys.
- The status bar keeps the game-list source and the "Update available" link
  visible; a long notice takes the rest of the line, is truncated, and shows its
  full text on hover. Disabled Start/Stop explain why in a tooltip.
- The Details tab names the executable that will be launched and its arguments
  ("Will launch: hl2tf.exe -game tf") and marks skipped or rejected entries.
- The selected running row is one continuous highlight; its elapsed time is a
  label instead of a second button.
- Outlines, checkboxes and panel borders reach 3:1 non-text contrast, and
  disabled button labels are no longer faded twice (5.7:1).
- Running rows are identified by game id, so Stop acts on the selected game even
  after another spoof exited first.
- The selected game is cleared when the search filter no longer matches it,
  matching the C# app.
- Auto-stop now counts from when it is enabled: a spoof already older than
  20 minutes is not killed the moment the option is switched on, but still stops
  20 minutes later; spoofs started afterwards get the full 20 minutes.
- Start/Stop are only enabled when they can act; the previous log is kept as
  `forger.prev.log` (the file also rotates at 5 MiB instead of being emptied).
- The spoof executable copy is written atomically (temp file + rename) so a
  crash cannot leave a half-written file, and it is skipped when the copy is
  already identical.
- Darker theme with 4.5:1 text contrast, visible panel borders and checkboxes.

### Fixed

- A crash's PANIC line survives to the next launch: it is written synchronously
  through the log file handle and the previous log is kept.
- Enabling "Auto-stop after 20 min" no longer instantly kills a spoof that is
  already older than the limit.
- A second launch no longer starts a second app instance.
- Starting a spoof whose stub executable has disappeared (for example removed by
  antivirus) retries the install instead of failing.
- A spoof stub that exits immediately no longer produces a spurious start error
  from the job-object assignment.
- A warning or error notice no longer keeps the window repainting once per second
  while the app is idle.
- A successful game-list load or Retry clears the failed-load error notice.
- A startup thread that cannot be spawned ends in the normal failed state with
  Retry instead of a spinner that never stops.
- If the application folder cannot be resolved the app no longer falls back to
  empty paths: Start stays disabled and the reason is shown in the status bar.
- The search box is named "Search games" for screen readers.

## [0.2.0] - 2026-12-11

The flash-sweep release: smaller, faster and closer to the prototype. It includes
everything in 0.1.0.2 below.

### Changed

- Smaller: the app is linked with fat LTO (8.61 MB to 8.22 MB; 9.97 MB before
  0.1.0.2). The embedded stub keeps thin LTO, which antivirus heuristics accept.
- Faster start: the spoof stub is installed on a background thread instead of
  before the window opens.
- Status bar: clicking "Update available" again closes the update card; the
  list status shows no caption while a check runs; the card's buttons fade and
  press like the prototype's, and the reset-widths icon matches it.
- Wide window: the empty detail pane is centred in its content area, the search
  row lines up with the collapse button, the resize line fades in and out (at
  once with reduced motion), arrow keys stop at the same width as dragging, and
  collapsing or expanding a pane moves focus to its rail or toggle.
- Running drawer and rail: a stopped game's icon stays for its row's 180 ms
  leave and the last one flies back to the rail; the count no longer pops when
  the drawer reopens; the list ends clear of the player; row borders and Stop
  ease on hover; rows scrolled out of view do no timer work; the controls show
  the pointer.
- Player: Play and Stop are named for their game for screen readers, the goal
  menu is a listbox named "Session goal", and the goal picker darkens while its
  menu is open. A second theme change reveals from the control that made it.

### Security

- serde_json 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659):
  the game list is parsed from the network.

## [0.1.0.2] - 2026-12-09 (snapshot)

### Added

- Settings: "Confirm before closing" (on by default) asks "Stop running games?"
  before the window closes while games are showing on Discord.
- Settings: a "Data folder" row shows where settings, logs and the cache live.

### Changed

- Smaller and lighter: egui's bundled fonts are gone (exe 9.97 MB to 8.57 MB) and
  Windows fonts are loaded once instead of copied; emoji and symbols load from
  Segoe UI Symbol when a name needs them.
- Typing in the search selects the first match and starts the list at the top,
  as in the prototype; typing narrows the previous results (about 3x faster on
  25,000 games). The search box is disabled while the list loads.
- Escape clears the search only while typing in it.
- Settings dialog: the prototype's close X, a 200 ms fade out, an inert backdrop,
  eased switch tracks, pointer cursors, and one step per arrow key.
- List: the hint, wide-window end padding, scrollbar fade timing and the muted
  square behind icons match the prototype.

### Fixed

- The update check and the GitHub links point at this repository, and snapshot
  versions (`v0.1.0.2`) compare correctly.
- A proxy or captive-portal page instead of the game list no longer replaces a
  working saved list; an empty saved list is downloaded again.
- The offline warning clears after the next successful check.
- Unreadable `preferences.json` is kept as `preferences.json.bak` instead of
  losing per-game goals.
- Scrolling the activity log no longer stalls icon loading.
- Leftover temporary stub copies are cleaned up.

## [0.1.0.1] - 2026-12-07 (snapshot)

### Changed

- The Play/Stop button is a 44 px rounded square (DESIGN.md's standard control
  size and 8 px corners) instead of a 48 px circle; its focus ring (2 px, 2 px out,
  concentric) and shadow follow the shape.

## [0.1.0] - 2026-11-27

Rust port of the C# WinForms Discord Game Spoofer.

### Added

- `forger-app`: eframe/egui desktop UI with searchable games list, running-spoof list
  with elapsed time, executable details panel, log panel, auto-stop checkbox and
  update indicator.
- `forger-core`: GUI-free catalog loading, case-insensitive search, spoof-path
  validation and selection, stub installation, process supervision, HTTP client,
  update check, data-folder resolution and logging with a log file.
- `forger-stub`: small Win32 placeholder window, built with a size-optimized profile
  and embedded into the application executable.
- Placeholder executable is embedded, so no external `blank.exe` is required.
- Job-object supervision: spoofed processes are killed when the app exits or crashes.
- Data root falls back to `%LOCALAPPDATA%\DiscordGameForger` when the executable's
  folder is not writable, and `logs\forger.log` is always written.
- Packaging script (`tools/package.ps1`), CI and release workflows, golden-file tests
  generated by the C# oracle.

### Changed

- Reimplemented in Rust with the same feature set and layout as the original.
- "Auto Stop after 20min" is wired to the supervisor and applies to running and future
  spoofs.
- Elapsed time shows total hours, so runs past 24 hours no longer wrap.
- Update check uses semver comparison and a non-modal `(update)` marker in the title
  bar.
- Executable entries beginning with `>` are accepted: the stub is launched with the
  entry's arguments in `bin\games\by-id\<id>\`.
- Path validation is stricter and the first valid Windows executable is used; rejected
  paths no longer discard the game.
- List order is deterministic: lowercase name, then name, then id.
- Game names are trimmed and games without executables are handled as empty, matching
  the original loader's behavior.
- UI strings renamed for the new product name; the "UI may lag" note was removed.

### Fixed

- No startup failure when the placeholder executable is missing: the stub is embedded
  and re-extracted on demand.
- Spoofed processes are no longer orphaned after the app closes or crashes.
- The "Auto Stop after 20min" checkbox now takes effect instead of being ignored.
- Timers no longer wrap at 24 hours.
- Games whose executable names contain `>` are no longer rejected by the validator.
- Search no longer lags on the full game list; the list is virtualized.
- Start errors are logged and shown in a dialog instead of crashing or failing
  silently.
