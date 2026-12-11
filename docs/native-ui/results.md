# Native UI parity: results

Branch `feature/native-ui`. The audit aligns the portrait and wide egui surfaces with `game-spoofer-desktop.html`; the fixtures below show which states were checked and where they still differ.

## After the parity audit

- [Dark comparison](parity/after-audit/compare-dark.png) and [light comparison](parity/after-audit/compare-light.png): eight states per theme. Left is the current HTML rendered in Chromium; right is the egui UI at `58d95bf` rendered offscreen. Both used the local sample catalog and synthetic running state. No live game or Discord session was driven. Raw captures are in `parity/after-audit/{prototype,native}/{dark,light}/`.
- Portrait: selected game, Settings, playing toast, Running drawer, collapsed rail/Activity, and goal menu. Wide: populated detail and Running panel, plus a loading list/detail. The HTML loading capture has no selection; the native fixture supplies a selected game ID to exercise the detail skeleton. The list skeletons show the thumbnail slots; asynchronous thumbnail loading was not visually rechecked.
- The egui harness adds an 8 px outer inset and uses fixture timers and logs. Scroll position, mock update availability, and the native version label differ. Chromium's light panels render warmer than the native panels in these captures, even with both using the bundled Inter faces. The fixture checks do not establish pixel-for-pixel or live-window parity.
- One fresh whole-branch review found three issues, all addressed: keyboard shortcuts reopen collapsed Games (`8f40b44`), the long-goal island keeps Stop in bounds at 320 and 360 px (`677a0ec`), and explicit catalog refresh revalidates a fresh cache (`e709a32`, fake fetcher only). The wide close-on-last-row test also verifies focus and typing (`6bf1989`). A combined mid-animation theme-flip check for the drawer, goal menu and toast remains unverified.
- Release at `6bf1989`: **9,972,224 B** (9.97 MB), down **90,624 B** from the previous 10,062,848 B build. The removed `Inter-Bold.ttf` was 214,248 B; the net executable delta includes all other audit changes.
- Full workspace suite at `58d95bf`: 431 passed, 0 failed, 5 ignored. At `779749e` (re-verified 2026-12-07): 434 passed, 0 failed, 5 ignored, including the process-launch tests. Clippy with warnings denied, foundation, palette, artifacts and release build passed. No fresh startup, memory or CPU measurements: the live capture path was not run.

## Flash sweep: before

`pwsh tools/measure.ps1 -Exe target/release/DiscordGameForger.exe -Runs 3` on the release build of `0f5a4f0` (v0.1.0.1), warm data folder, no game started. `first_paint_ms` waits for the window to be *visible* (eframe creates it hidden until the first frame), so it is not comparable with the older `window_visible_ms`, which stopped at window creation.

| Metric | Run 1 | Run 2 | Run 3 | Median |
|---|---|---|---|---|
| exe size | 9,973,248 B | | | 9,973,248 B |
| First paint | 402 ms | 301 ms | 309 ms | 309 ms |
| Game list loaded | 1,670 ms | 360 ms | 431 ms | 431 ms |
| Idle private memory | 104.2 MB | 104.1 MB | 103.5 MB | 104.1 MB |
| Idle CPU | 0.00 ms/s | 0.00 ms/s | 0.00 ms/s | 0.00 ms/s |
| Threads | 17 | 17 | 17 | 17 |

## Flash sweep: after

The same command on the release build of 0.2.0 (fat LTO for the app, thin for the stub), warm data folder, no game started.

| Metric | Before (0.1.0.1) | After (0.2.0) | Change |
|---|---|---|---|
| exe size | 9,973,248 B | 8,218,624 B | -1,754,624 B (-17.6 %) |
| First paint | 309 ms | 300 ms | -9 ms |
| Game list loaded | 431 ms | 362 ms | -69 ms |
| Idle private memory | 104.1 MB | 94.2 MB | -9.9 MB |
| Idle CPU | 0.00 ms/s | 0.00 ms/s | none |
| Threads | 17 | 17 | none |

Runs (after): first paint 483 / 300 / 287 ms, list 750 / 362 / 350 ms, idle 94.6 / 92.9 / 94.2 MB.

Search on 25,000 games (`cargo test --release -p forger-app filter_25k_keystrokes -- --ignored --nocapture`): typing narrows the previous results in 0.12 ms per keystroke against 0.37 ms for a full catalog scan.

Where the bytes went: egui's bundled fonts (-1,403,904 B), fat LTO (-389,632 B); the rest of the difference is new code.

## Parity after 0.2.0

[Dark comparison](parity/v0.2.0/compare-dark.png) and [light comparison](parity/v0.2.0/compare-light.png): the eight prototype states per theme (six portrait at 400 × 640, two wide at 1152 × 710). Left is the prototype rendered in Chromium (`parity/after-audit/prototype/`); right is the egui UI rendered offscreen with the sample catalog, without kittest's 8 px margin. Raw renders are in `parity/v0.2.0/native/{dark,light}/`. Re-run with:

```
$env:DGF_PARITY_OUT = "docs\native-ui\parity\v0.2.0\native"
cargo test -p forger-app --features parity-capture capture_parity_fixture -- --ignored
pwsh tools/compare.ps1 -Native docs\native-ui\parity\v0.2.0\native\dark -Reference docs\native-ui\parity\after-audit\prototype\dark -Out docs\native-ui\parity\v0.2.0\compare-dark.png
```

Fixed from this comparison: the list header was 6 px too tall (a 24 px box plus 8 px, where the CSS border-box is 18 + 8 = 26 px), and clearing the search scrolled to a selection far below the fold where the prototype stays at the top.

Differences that remain, and why:
- Light-theme tint and the dark `--fg`: the reference shows a pinkish tone (dark `--fg` renders as 240, 233, 235). `oklch(from #475569 …)` keeps #475569's hue (269°), which gives the native 233, 235, 241; the reference matches hue 0°, a quirk of the Chromium build that rendered it.
- The 1 px window border and rounded corners: drawn by Windows for the native window.
- The Play button is a 44 px rounded square (owner-approved), Settings has the two added rows, and the toast in the render is mid-fade (it runs on the real clock).
- Fixture data: 208 vs 209 games, the prototype's simulated "Update available", the timer value.

The remaining sections describe the pre-audit port and its historical measurements.

## Visual evidence

- `parity/compare.png`: prototype reference (left) and native (right), dark, for p1 to p5, at the same scale.
- `parity/final/{dark,light}/p1…p6`: the final native captures of every reference state, plus the goal menu (p6), which has no prototype raster.
- `parity/a…e`: per-component light and dark shots (a: title bar, status bar, activity, toast; b: search and list; c: island and goal menu; d: drawer and rail; e: settings and the custom duration dialog).
- `parity/wide/{dark,light}`: the wide layout.
- `parity/motion/`: three frames each way of the circle theme reveal.
- `final/01…12`: the full keyboard-driven flow used for the metrics.

## Known differences from the prototype

- The prototype's light theme has no reference raster; light was checked against the CSS values and by eye.
- The prototype scrolls the selected row so it ends 16 px under the island in p1; the native list keeps the selected row fully above the island, so its list sits about 22 px further down.
- egui cannot break text after a hyphen: "reduced-motion" in Settings wraps as a whole word (same line count and height).
- The goal menu has one shadow instead of two (egui frames take a single shadow); the island keeps both.
- Captions can be shown by keyboard focus that UI Automation gives a control; a real mouse click hides them, as in the prototype.
- Warnings and errors stay on screen until replaced; only Info toasts use the prototype's 2.2 s life, so a failure is never visible for just two seconds.
- Looping ambient animations (the island's eq bars, the drawer's pulsing dot) repaint at 20 fps instead of the display rate (they move less than a pixel per frame, so the look is the same) and only while the window is in front.

## Metrics

Release build, `tools/capture.ps1 -NativeUI` on the same machine. Final values are the median of three runs (raw runs: 304/286/297 ms visible; 64.1/68.8/45.3 ms/s with one game running).

| Metric | Baseline (before the port) | Final | Change |
|---|---|---|---|
| exe size | 9,010,688 B (9.01 MB) | 10,062,848 B (10.06 MB) | +1.05 MB, of which 0.85 MB is the four embedded Inter faces |
| Window visible (startup) | 344 ms | 297 ms | −47 ms |
| Catalog loaded | 2,233 ms | 1,798 ms | −435 ms |
| Idle CPU after load | 0 ms/s | 1.6 ms/s in the first 10 s (icons still arriving); 0.00 to 0.78 ms/s once settled (warm cache, 15 s settle, 20 s sample) | ≈ 0 |
| Idle private memory | 98.2 MB | 106.0 MB in the first 10 s; 97.5 to 99.4 MB settled | ≈ same |
| Idle threads | 13 | 17 | +4 (icon loader) |
| CPU with one game running, app behind Discord or the game | 1.6 ms/s | 1.6 ms/s | same |
| CPU with one game running, app in front | 1.6 ms/s | 48–64 ms/s | the prototype's eq bars animate while you look at the app (see below) |
| Private memory, one game running | 98.5 MB | 111.5 MB | +13 MB (icon textures) |
| Close to exit | 116 ms | 120 ms | ≈ same |

### CPU while a game is running

The prototype animates the island's three eq bars for as long as a game plays. A browser composites that animation on the GPU for almost nothing; egui redraws the whole window each frame, so the native app costs about 2 ms of CPU per frame. Capping the loop at 20 fps brought it from about 70 ms/s down to about 50–65 ms/s (6 % of one core) while the window is in front. By the owner's decision the loop only runs while the window has focus: behind Discord or the game the bars rest and the app is back to 1.6 ms/s (measured), and they resume as soon as the window comes to the front. With nothing running, the app requests no frames and idles at 0.

### Targets the owner set at the start

- About 0 idle CPU: met.
- Window visible in at most 200 ms: not met (297 ms), though faster than before the port.
- About 2 MB exe and about 15 MB idle private memory: not met. They depend on the egui/eframe runtime and the embedded fonts, not on this UI work; the owner was told up front these would likely be missed.

## Tests

`cargo test --workspace`: 314 passed, 0 failed, 5 ignored (186 at the start of the port). `cargo clippy --workspace --all-targets -- -D warnings`: clean. `node tools/parity-check.mjs foundation|palette|artifacts`: OK.

Removed with the old wide UI: tests for controls the prototype dropped (the auto-stop checkbox, the catalog source label, disabled-button tooltips, contrast of the old palette). The behaviours that remain (count grouping, start needs a selection, offline warning, the activity pane keeping its keys) are still tested.
