# Native UI parity: results

Branch `feature/native-ui`. The egui app is now a copy of the OpenDesign prototype `game-spoofer-desktop.html` in the portrait window (400 x 640) and in the wide window (880 px and up), in light and dark.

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
