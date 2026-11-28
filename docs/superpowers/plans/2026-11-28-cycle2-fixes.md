# Cycle 2 fixes (from the 10-reviewer post-implementation review, `%TEMP%\dgf-review\reports2\S01–S10.md`)

Global constraints: same as `2026-11-28-improvement-cycle1.md` (verify APIs in pinned sources; edition 2024 SAFETY comments; no new dependencies; tests per fix; parity goldens stay green).
Rejected after verification: S09-F1 (catalog filters empty executables, catalog.rs:42), S05-F11 (after2 metrics show 0.0 ms/s). Deferred: S08-F1 upstream URLs (owner decision D6), S05-F2/F3/F5 (measured negligible or one-time), S08-F4 9 MiB gate (kept).

## C2-core (owns `crates/forger-core/src/logging.rs`, `cache.rs`, `instance.rs` and their tests)
- K1 (S06-F2, regression): a failed rotation must never leave the log file handle `None`; fall back to truncating/reopening the current file in place and keep logging (and PANIC lines) working. Test with a rotation that cannot rename.
- K2 (S06-F3): a cache mtime in the future is stale, never "fresh forever". Test.
- K3 (S01-F5): a downloaded catalog that parses but contains no games with executables must not replace an existing good cache; treat it like a failed refresh (use the cache, `Offline`-style source with a readable reason). Test.
- K4 (S04-F5): `save` writes body then ETag atomically per file; if the body write fails, the old ETag file is removed (never pair an old body with a new ETag). Test.
- K5 (S10-F3): `focus_existing` returns true only if the window was found AND `SetForegroundWindow` succeeded (or the window is already foreground).

## C2-app (owns `crates/forger-app/**`, `README.md`, `CHANGELOG.md`)
- A1 (S05-F1, S10-F2, S07-F3, S09-F4 — regression): schedule the 1 s repaint only when a spoof is running or an expiring (Info) notice exists; Warn/Error notices persist without repaints.
- A2 (S10-F1, S07-F1, S04-F3): a successful catalog load/Retry clears a catalog error notice.
- A3 (S06-F1, S01-F2, S07-F2): on Start, if the stub file is missing on disk (not only when `stub_path` is None), call `ensure_stub` again.
- A4 (S02-F4): if the data root cannot be resolved, never use an empty/relative path; Start stays disabled with an explanatory error notice.
- A5 (S02-F3): a failed startup/catalog thread spawn produces the same failed state with Retry (never an endless spinner).
- A6 (S08-F5, S09-F3, S07-F4, S03-F5, S04-F4): Up/Down/Enter/Delete act on the games/running lists only when the search box or no widget has keyboard focus — never while the Details/Log text panes have focus (they keep normal caret/scroll/selection behaviour).
- A7 (S10-F4, S01-F4, S09-F5): status bar: the cache-source text and the update link always stay visible on the right; the notice takes the remaining width, truncated, with the full text as hover tooltip.
- A8 (S10-F5, S03-F2, S09-F2): Details shows which executable will be launched and its arguments ("Will launch: hl2tf.exe -game tf") and marks the other win32 entries that are skipped/rejected; for a game with no valid path say so plainly. Keep the NoValidPath dialog's C# text.
- A9 (S03-F1, S03-F3): disabled Start/Stop show a hover reason ("Select a game first", "Already running", "Game list is still loading", …); enabled Start/Stop tooltips mention Enter / Delete.
- A10 (S03-F4): the search box's accessible name is "Search games".
- A11 (S07-F5): a selected running row is one continuous highlight; the time cell is a label, not a button.
- A12 (S06-F4, S04-F2): non-text contrast ≥ 3:1 for input/checkbox outlines and panel borders against their backgrounds.
- A13 (S01-F1, S04-F1): disabled button text is not faded twice (account for egui's `disabled_alpha`); target ≥ 3:1 for disabled labels.
- A14 (S06-F5, S01-F3): minimum window 640×420; clamp the games panel's max width so the top bar never overlaps at the minimum size.
- A15 (S02-F1): README/CHANGELOG describe the current behaviour (notices/status bar, update link, keyboard rules).
Evidence: rebuild release, run `tools/capture.ps1` to `%TEMP%\dgf-review\after3` and inspect every screenshot; gates fmt/clippy/test/release OK; smoke test OK.
