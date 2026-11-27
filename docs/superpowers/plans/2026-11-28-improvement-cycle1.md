# Improvement Cycle 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Fix the verified defects and UX gaps found by the 20-reviewer review (consolidated in `%TEMP%\dgf-review\CONSOLIDATED.md`, clusters `Cnn`) without feature bloat or rewrites.

**Architecture:** Unchanged three-crate workspace. Core tasks T1–T4 own disjoint files and run in parallel; UI task T5 consumes their APIs afterwards.

**Tech stack:** as before (Rust 1.93.1, eframe/egui =0.35.0, ureq 3.5.2, windows-sys 0.61). No new dependencies.

**Spec:** the consolidated findings + the lead's rulings below. Original plan: `2026-11-27-discord-game-forger.md` (its Global Constraints still apply).

## Global Constraints
- All constraints of the 2026-11-27 plan (no guessed APIs: verify in `%USERPROFILE%\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\`; edition 2024 unsafe rules + `// SAFETY:`; thiserror errors with readable Display; `log` macros; tests per module).
- Exact C# path parity for every game the C# app could start must stay (golden_paths); search results must stay a superset of the C# golden results.
- Each task: `cargo fmt --all --check`, `cargo clippy -p <crates> --all-targets --locked -- -D warnings`, `cargo test -p <crates> --locked` in its own worktree. Full-dataset goldens: env `DGF_FULL_SNAPSHOT=C:\Users\user\Desktop\VS Projects\DiscordGameForger\tests\fixtures\full\detectable.json`, `DGF_FULL_GOLDEN_DIR=...\tests\fixtures\full\golden`.

## Lead rulings
- Window becomes resizable with min size 743×480 (C20); contrast fixed by darker fills, white labels kept (C07); stub window stays visible but never activates and is painted dark with an explanation (C10); upstream URLs stay (owner decision D6); memory: cheap wins only (C33).
- Not in scope: launcher-preference (C30, breaks parity without evidence), settings persistence (C32), popularity sort (C40), signing (needs a certificate), quoting in `>` arguments (C31: no quoted arguments exist in the data).

## Review Focus
1. Stop after an earlier spoof exited must stop the selected game (C01).
2. Offline start with a cache must show the cached list and say so; without a cache it must offer Retry (C03/C04).
3. A second launch must not start a second app; it focuses the first (C17).
4. Enabling Auto Stop must not instantly kill a spoof older than 20 minutes (C28).
5. A crash's PANIC line must survive the next launch (C16, R10-F7).

---

### T1 — Launch arguments for plain executables (Worker; owns `crates/forger-core/src/spoof_path.rs`, `crates/forger-core/tests/golden_paths.rs`)
- Plain entries carry `arguments` too (6 in the data: `hl2tf.exe -game tf`, `left4dead2.exe -game left4dead2`, `garrysmod/hl2.exe -game garrysmod`, …) — R03-F8. `select_launch_target` must set `args = arguments.split_whitespace()` for plain targets as well.
- golden_paths: C#-startable games keep the exact path; args equal the chosen entry's split `arguments` (empty when absent). Add a unit test with `hl2tf.exe`/`-game tf`.

### T2 — Catalog cache, conditional refresh, aliases (Worker; owns `model.rs`, `catalog.rs`, `search.rs`, `net.rs`, `cache.rs`, `tests/golden_catalog.rs`)
- `model::Game` gains `#[serde(default, deserialize_with = …null_as_empty…)] pub aliases: Vec<String>` (C26).
- `Catalog`: keep `lower_name`; add lowercase aliases; `search::filter` matches the name OR any alias (substring, same normalization). golden_catalog search assertion: C# ids ⊆ ours and every extra id matches via an alias. Drop the duplicate full-name copy only if it is free (C34).
- `net.rs`: add to `Fetcher` a provided method `fn get_conditional(&self, url: &str, etag: Option<&str>) -> Result<Fetched, NetError>` (default: calls `get`, returns `Fetched::Body { body, etag: None }`), `pub enum Fetched { Body { body: Vec<u8>, etag: Option<String> }, NotModified }`. `HttpFetcher` overrides it: sends `If-None-Match`, maps 304 → `NotModified`, reads `ETag` header. Verify ureq 3.5.2 header/304 APIs in source (`ureq::Error::StatusCode` is returned for 4xx/5xx only — confirm 304 handling).
- New `cache.rs`:
```rust
pub enum CatalogSource { Fresh /* cache < 1 h, no request */, Downloaded, NotModified, Offline { error: String } }
pub struct LoadedCatalog { pub catalog: Catalog, pub source: CatalogSource, pub cache_age: Option<Duration> }
#[derive(Debug, thiserror::Error)] pub enum LoadError { /* readable: network failure with no cache, invalid JSON, … */ }
pub const CACHE_FILE: &str = "detectable.json"; pub const ETAG_FILE: &str = "detectable.etag"; pub const MAX_AGE: Duration = Duration::from_secs(3600);
pub fn load_catalog(fetcher: &dyn Fetcher, url: &str, cache_dir: &Path) -> Result<LoadedCatalog, LoadError>;
```
  Order: cache younger than MAX_AGE → parse it (Fresh). Else conditional GET with stored ETag: 200 → parse, then write body + etag atomically (temp file + rename), Downloaded; 304 → parse cache, touch mtime, NotModified; network error → parse cache if present (Offline), else Err. A corrupt cache is deleted and treated as absent. All with fake-Fetcher unit tests (tempfile dirs).

### T3 — Log retention, panic hook, single instance (Worker; owns `logging.rs`, `instance.rs`)
- `attach_file`: if the file exists and is non-empty, rename it to `forger.prev.log` (replacing) before creating the new one (C16). Size cap: rotate to `.prev` instead of `set_len(0)`.
- Panic hook writes through the same synchronized file handle as the writer so the PANIC line cannot be overwritten (R10-F7). New signature: `pub fn install_panic_hook()` (no args) — installed first thing in `main`; writes to the attached file if any, always to the ring, then the MessageBox (unless `DGF_NO_CRASH_DIALOG`).
- New `instance.rs` (C17):
```rust
pub struct InstanceGuard { /* mutex HANDLE, closed on drop */ }
pub fn acquire(name: &str) -> std::io::Result<Option<InstanceGuard>>; // CreateMutexW; None when GetLastError()==ERROR_ALREADY_EXISTS
pub fn focus_existing(window_title: &str) -> bool; // FindWindowW + ShowWindow(SW_RESTORE) if minimized + SetForegroundWindow
pub const MUTEX_NAME: &str = "Local\\DiscordGameForger";
```
  windows-sys features already enabled on forger-core: `Win32_Foundation`, `Win32_System_Threading`, `Win32_UI_WindowsAndMessaging` (verify each fn's feature gate in source; report if a feature is missing instead of editing Cargo.toml).

### T4 — Supervisor, stub install, stub window (Worker; owns `supervisor.rs`, `stub.rs`, `crates/forger-stub/src/main.rs`, `crates/forger-stub/tests/supervisor.rs`)
- C27: `ERROR_ACCESS_DENIED` from `AssignProcessToJobObject` is success only if `child.try_wait()` shows the child already exited; otherwise kill it and return `SpawnError::Io`.
- C28: `set_auto_stop(Some(limit))` gives running entries `deadline = max(started, now_when_enabled) + limit`; new entries `started + limit`. Test: entry older than limit is not killed on enable.
- C46/R02-F17: `install_spoof_exe` copies to a temp file in the target folder then renames (atomic); compares file length first and only then bytes. Sharing violation (32) on replace → `Existing` (unchanged).
- C10: stub shows with `SW_SHOWNOACTIVATE` (never steals focus), dark background (rgb 17,24,39) via a class brush, paints two lines with `DrawTextW` in rgb(226,232,240): "Spoofing <game> for Discord" / "Close this window or press Stop in Discord Game Forger"; size ~360×100. Keep it visible (Discord needs a window; minimizing is unverified). Verify every Win32 API/constant in windows-sys 0.61.2 source; add needed features only to `forger-stub/Cargo.toml` and report it.
- R02-F13: check whether `Win32_Security` / `Win32_System_Threading` are really unused in forger-core (CreateJobObjectW's cfg gate!) — report, do not edit Cargo.toml (T3 needs Threading).

### T5 — UI overhaul (after T1–T4 merge; owns `crates/forger-app/**`)
State (`state.rs`): running selection keyed by `game_id` (C01); clear `selected_game` when the filter hides it (C02, C# parity); Start/Stop enabled only when actionable, every refusal shown in a status line, not log-only (C08, C09, R20-F5 external exit notice); retry catalog (C04); `ensure_stub` retried on Start when missing (R11-F11); startup runs version check and catalog load on separate threads (C06) with `cache::load_catalog` (C03) — cache dir `<data root>\cache`.
UI (`app.rs`, `theme.rs`): resizable layout (min 743×480) with left games panel, running table with headers (Game / Time / per-row Stop) in ONE scroll area (C20, C21, C44, R12-F17); bottom panel titled "Details" / "Log" (C25); empty states (C05) and loading spinner (C37); status/notice line for errors, offline/cached source and Retry; truncation only for list rows with full-name tooltips (C11, C12); log as selectable text (copy); row height from `ui.spacing().interact_size.y` (C22); keyboard: Ctrl+F focuses search, Esc clears it, Up/Down move selection, Enter starts (C19); dialogs close on Esc/backdrop via `ModalResponse::should_close` (C24); update marker readable and clickable (C13); contrast ≥ 4.5:1 for all text on fills (C07); visible panel borders/checkbox (C39); no white focus stroke on the search box (R01-F13); accesskit enabled + accessible label for search (C18, C42) if the size cost is acceptable; CJK fallback font if present (C41); dark title bar if the pinned eframe/winit expose it (C52); manifest version generated from the crate version (R04-F16).
`main.rs`: `install_panic_hook()` first; single instance via `instance::acquire` → if taken, `focus_existing(PRODUCT_NAME)` and exit.

### T6 — Verification
All gates (fmt, clippy, test, golden-full, release), `tools/capture.ps1` before/after metrics + screenshots, smoke test, owner re-checks Discord detection (stub window change).
