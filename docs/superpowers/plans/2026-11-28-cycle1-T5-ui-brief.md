# Cycle 1 — T5 UI brief (requirements; exact values are binding)

Owns: `crates/forger-app/**`, `Cargo.toml` (workspace: only the eframe feature list), `crates/forger-core/src/config.rs` (may add constants only), `tools/capture.ps1`, `tools/smoke.ps1`.
Core APIs available (read their source; do not change them): `cache::{load_catalog, LoadedCatalog, CatalogSource, LoadError, MAX_AGE}`, `search::{filter, details_text}` (filter now also matches aliases), `logging::{init, install_panic_hook() /*no args*/, LogHandle, RING_CAPACITY}`, `instance::{acquire, focus_existing, MUTEX_NAME}`, `supervisor` (unchanged API; `set_auto_stop` now counts from enable time), `stub::{ensure_stub, install_spoof_exe}`, `spoof_path::select_launch_target` (now returns args for plain entries too), `net::HttpFetcher`, `update::check`.

## main.rs
1. `logging::init()`, then `logging::install_panic_hook()` immediately.
2. `instance::acquire(instance::MUTEX_NAME)`: `Ok(None)` → `instance::focus_existing(PRODUCT_NAME)`, log it, exit 0. `Err` → warn and continue. Keep the guard alive for the whole run.
3. Data root as now; cache dir = `<data root>\cache` (create it). Startup work runs on TWO threads (C06): version check and catalog load (`cache::load_catalog(&HttpFetcher::new(), DISCORD_DETECTABLE_URL, cache_dir)`), each sending its own message.
4. After the window exists: `ctx.send_viewport_cmd(ViewportCommand::SetTheme(SystemTheme::Dark))` (dark title bar, C52).
5. Window: `with_inner_size([900, 600])`, `with_min_inner_size([743, 480])`, resizable, maximize allowed.
6. `build.rs`: generate the manifest's `assemblyIdentity version` from `CARGO_PKG_VERSION` (`major.minor.patch.0`) instead of the hard-coded `0.1.0.0` (R04-F16).

## state.rs (UI-independent; unit-test every rule)
- Running selection is `Option<String>` game_id, never an index (C01). Stop acts on that id; it stays correct when other rows exit.
- When the query changes and the selected game is no longer in `filtered`, clear `selected_game` and reset details to the placeholder (C02; the C# app cleared its selection too).
- `can_start()`: catalog loaded AND a game selected AND not already running. `can_stop()`: a running row selected.
- Notices (C08, C09, R20-F5): `pub notice: Option<Notice>` with `Notice { level: Info|Warn|Error, text, at: Instant }` shown in the status bar; every refusal/failure that today is log-only also sets a notice; the external-exit event sets "<game> stopped: the placeholder process exited."; keep logging as now. Specific error text: include the error's Display (e.g. "Could not start Sea of Stars: access denied …") instead of only "An unexpected error occurred" (C09); modal dialogs only for: catalog load failure with no cache (offer Retry in the list instead of a modal), and NoValidPath (keep its exact C# text and Yes/No).
- Retry (C04): `retry_catalog()` restarts the catalog thread; while loading, list shows the loading state.
- Catalog source for the status bar: `Fresh`/`NotModified` → "Game list from cache (updated N min ago)"; `Downloaded` → "Game list updated"; `Offline` → Warn notice "Offline — showing the cached game list from N min/h ago".
- Stub retry (R11-F11): if the stub is missing at Start, call `ensure_stub` again before failing.
- Auto-stop label text derives from `config::AUTO_STOP_AFTER` (R11-F21): "Auto-stop after 20 min".

## Layout (app.rs) — egui 0.35 panels, no absolute rects
- Top bar (`Panel::top`, 8 px margins, height ≈ 36): search box (fixed width = left panel width, hint "Search games  (Ctrl+F)"), then right-to-left: Stop (danger fill), Start (primary fill), version label, auto-stop checkbox.
- Left panel (`Panel::left`, resizable, default 260, min 200): header "Games" + count in muted text ("10,469" / "12 of 10,469"); virtualized list with `show_rows` where the row height is exactly the rendered row height (`ui.spacing().interact_size.y`, C22); each row is a full-width selectable with the name truncated and the full name as hover text (C11, C12); `scroll_to_me` for keyboard-selected rows. Empty states (C05): no match → muted centred "No games match "<query>"" + small "Clear search" button; loading → `Spinner` + "Loading Discord's game list…"; failed → error text + "Retry" button.
- Central panel, upper part: section header "Running"; ONE `ScrollArea` with a `Grid` (striped) of columns: Game (truncated + tooltip) | Running for (monospace, `format_elapsed`) | per-row small "Stop" button (C21, C44, R12-F17). Clicking a row selects it. Empty state: muted "Nothing running — pick a game and press Start."
- Central panel, lower part: tab headers "Details" | "Log" (selectable labels; replaces the Toggle Log button, C25). Details: selectable read-only monospace text (no truncation). Log: read-only `TextEdit::multiline` over a joined `String` (rebuild only when new lines arrived), monospace, wraps, selectable/copyable, stick to bottom (C11).
- Status bar (`Panel::bottom`, height ≈ 24): left = current notice (colored by level; auto-clears Info after 8 s); right = catalog source text. When an update is available: a hyperlink "Update available: vX" to `config::RELEASES_URL` (add `pub const RELEASES_URL: &str = "https://github.com/devAxri/Discord-Game-Spoofer/releases";`) (C13).
- Dialogs: close on Esc / backdrop via `ModalResponse::should_close()` (C24); buttons right-aligned.

## Keyboard (C19)
Ctrl+F focuses search (select all). Esc: if search non-empty → clear it; else close dialog. Up/Down move the game selection within `filtered` (also when search has focus) and scroll it into view. Enter starts the selected game (when `can_start`). Delete stops the selected running row.

## Theme (theme.rs) — contrast ≥ 4.5:1 for every text/fill pair (C07)
Background #0A0E17, panels #111827, inputs #182032, borders #1F2937 (1 px panel strokes and checkbox outline so panels/checkbox are visible, C39), text #E2E8F0, muted #94A3B8, accent #38BDF8 (headers), primary fill #0369A1 (white text 5.93:1), danger fill #BE123C (white 6.0:1), selection fill #0369A1, warning text #FBBF24, error text #F87171, success text #4ADE80. Corner radius 4 on buttons/inputs/panels. Body 13 px, monospace 12 px, headers 13 px semibold. No white focus stroke on the search box (`selection.stroke` must not be reused as a 1 px white frame, R01-F13). Hover/disabled states must stay visible on filled buttons (C38).
Fonts: Segoe UI / Semibold / Consolas as now, plus LAZY CJK fallback (C41): the first time a game name containing Hangul, Kana or CJK ideographs is about to be shown, load `%WINDIR%\Fonts\msyhl.ttc` (fallback `msyh.ttc`; for Hangul `malgunsl.ttf`/`malgun.ttf`) and append it as a fallback to the proportional families; never at startup.
Accessibility (C18, C42): enable eframe's `accesskit` feature in the workspace Cargo.toml; report the release exe size before/after (gate limit 9 MiB — if it exceeds, report instead of raising it). Give the search box an accessible name via `Response::labelled_by` (the "Games" header label) or equivalent verified API.

## Tests and evidence
- Update `ui_tests.rs` to the new UI and add: selection-by-id survives an earlier row's exit (real `Supervisor` + stub as the existing test does; kill the first stub with `taskkill`, poll, Stop the selected second one and assert the first-started row is not the one stopped), filter clears a hidden selection, Start disabled without selection, empty-state text, Retry visible after `StartupMsg::Catalog(Err)` with a network error, Esc closes the dialog, Ctrl+F focuses search, Down/Enter keyboard start.
- Rewrite `tools/capture.ps1` and `tools/smoke.ps1` to drive the app by KEYBOARD (Ctrl+F, type, Down, Enter, Delete) instead of pixel coordinates; keep the metrics output format. Run `pwsh tools/capture.ps1 -Exe target\release\DiscordGameForger.exe -Out %TEMP%\dgf-review\after` and `pwsh tools/smoke.ps1 …` and inspect every screenshot yourself.
- Gates: `node tools/gate.mjs fmt|clippy|test|release` all OK (set DGF_NO_CRASH_DIALOG=1 for tests). Release gate must still pass (≤ 9 MiB).
