# Discord Game Forger Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Port the C# WinForms "Discord Game Spoofer" (`C:\Users\user\Desktop\VS Projects\DiscordGamePresnce\Discord game hoofer`, READ ONLY) to an idiomatic Rust Windows app named Discord Game Forger.

**Architecture:** Cargo workspace. `forger-core` = all logic, GUI-free and unit-tested. `forger-app` = thin eframe/egui 0.35 UI, embeds the stub. `forger-stub` = tiny Win32 window launched under a game's exe name.

**Tech stack:** Rust 1.93.1 (pinned), eframe/egui =0.35.0 (glow), ureq 3.5.2 (rustls+ring, gzip, platform-verifier), serde/serde_json, thiserror 2, log 0.4, semver 1, windows-sys 0.61, winresource 0.1.34.

**Spec:** the approved Phase-1 migration plan (decisions D1–D7, behavior changes B1–B12), summarized in Global Constraints below.

## Global Constraints

- Never modify the original C# folder. Never add dependencies beyond the workspace `Cargo.toml` without approval.
- Product name only via `forger_core::config::PRODUCT_NAME` ("Discord Game Forger").
- **No guessed APIs.** Verify every third-party API against Context7 (`curl "https://context7.com/api/v1/<id>?type=txt&tokens=3000&topic=<words>"`; ids: `/algesten/ureq`, `/emilk/egui`, `/benjaminri/winresource`, `/websites/rs_egui_kittest_0_33_1`) **and** against the pinned source in `%USERPROFILE%\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\<crate>-<version>\` (authoritative: Context7 lacks egui 0.35). windows-sys: grep `windows-sys-0.61.2\src`.
- Edition 2024: unsafe ops inside `unsafe fn` need `unsafe {}` (lint denied); every `unsafe` block gets a `// SAFETY:` comment.
- Library code never panics on bad input; errors are `thiserror` enums whose `Display` is a readable sentence (used in "Failed to load games: {e}").
- Log with `log::info!/warn!/error!` only. User-facing log strings keep the C# wording, with "Discord Game Spoofer" → PRODUCT_NAME.
- Each module carries its own unit tests (`#[cfg(test)]`). `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo fmt --check` must pass.
- Golden files in `tests/fixtures/golden/` were produced by the C# logic (oracle in `tools/golden-oracle`) on `tests/fixtures/detectable_sample.json`; golden `gamePath` is `C:\DGF\app\bin\games`. Full-dataset variants run as `#[ignore]` tests reading env `DGF_FULL_SNAPSHOT` (json) and `DGF_FULL_GOLDEN_DIR`.

## Approved behavior changes (B-list)

B1 own embedded stub replaces blank.exe · B2 Job Object kills stubs on exit/crash · B3 wire "Auto Stop after 20min" · B4 elapsed shows total hours past 24h · B5 update check `latest > local` (semver), non-modal · B6 `>` entries supported: stub launched with the entry's `arguments` · B7 stricter path validator, iterate to the first valid exe · B8 sort = (lowercase name, name, id) · B9 data root falls back to `%LOCALAPPDATA%\DiscordGameForger`; log file · B10 trim names, null executables = empty · B11 Start errors → log + dialog, never panic · B12 rename strings, drop the "UI may lag" text.

## Review Focus

1. A game whose every win32 exe is rejected → `SelectError::NoValidPath` (C# shows the "No valid game paths" dialog), never a panic.
2. Two games sharing an exe path (TF2/HL2/GMod all `>hl2.exe`) → distinct folders via `by-id\<id>`; starting both works.
3. Spoof exe already running / locked when re-copying (os error 32) → reuse the existing file.
4. Offline start → version and catalog failures are logged, UI stays usable, Start stays disabled only while loading.
5. Stub killed externally → supervisor reports `Exited` and the row disappears within ~1 s.

---

## Interfaces (all in `crates/forger-core/src/`, already declared in `lib.rs`)

Shared (done in T0): `model::{Game, Executable, WIN32}`, `Game::win32_executables()`, `config::*`.

### catalog.rs (Worker A)
```rust
#[derive(Debug, thiserror::Error)] pub enum CatalogError { #[error("invalid catalog JSON: {0}")] Json(#[from] serde_json::Error) }
pub struct Catalog { /* games, lowercase names, source_count */ }
impl Catalog {
    pub fn from_json(bytes: &[u8]) -> Result<Catalog, CatalogError>; // = from_games(serde_json::from_slice::<Vec<Game>>)
    pub fn from_games(games: Vec<Game>) -> Catalog; // trim names (B10); keep games with ≥1 executable (any OS, as C#); sort by (name.to_lowercase(), name, id) (B8)
    pub fn games(&self) -> &[Game];
    pub fn get(&self, index: usize) -> Option<&Game>;
    pub fn len(&self) -> usize; pub fn is_empty(&self) -> bool;
    pub fn source_count(&self) -> usize; // apps in the response (C# logs "Loaded {n} detectable games." with this)
    pub fn lower_name(&self, index: usize) -> &str; // precomputed name.to_lowercase()
}
```
### search.rs (Worker A)
```rust
pub fn normalize_query(query: &str) -> String;            // trim + to_lowercase
pub fn filter(catalog: &Catalog, query: &str) -> Vec<usize>; // catalog indices, catalog order; empty query = all
pub fn details_text(game: &Game) -> String; // exact C# text: no executables → "No executable details found."; else "Executable paths:\n" + " - {name}\n" per win32 exe
```
### logging.rs (Worker A)
```rust
pub const RING_CAPACITY: usize = 2000;
#[derive(Clone)] pub struct LogHandle { /* Arc<shared ring + seq> */ }
impl LogHandle {
    pub fn lines_since(&self, seq: u64) -> (Vec<String>, u64); // lines with seq > `seq`, and the latest seq
    pub fn attach_file(&self, path: &Path) -> std::io::Result<()>; // truncate, write buffered lines, then append via a background thread
}
pub fn init() -> LogHandle; // installs the global `log` logger once (Info); later calls return the same handle
pub fn format_line(h: u16, m: u16, s: u16, message: &str) -> String; // "[HH:mm:ss] message"
pub fn install_panic_hook(log_file: PathBuf); // sync append "[HH:mm:ss] PANIC: {info}", then MessageBoxW(PRODUCT_NAME + " crashed") unless env DGF_NO_CRASH_DIALOG is set
```
Local time via `GetLocalTime` (windows-sys `Win32_System_SystemInformation`). Lines over 5 MiB file size: truncate file and continue.

### spoof_path.rs (Worker B)
```rust
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)] pub enum PathError { /* Empty, BadChar(char), DotSegment, TrailingDotOrSpace, Reserved(String), TooLong, NotRelative, Escapes */ }
pub fn resolve_spoof_path(games_root: &Path, exe_name: &str) -> Result<PathBuf, PathError>; // split on '/', per-segment checks, containment check; pure, no I/O
#[derive(Debug, Clone, PartialEq, Eq)] pub struct LaunchTarget { pub exe_name: String, pub exe_path: PathBuf, pub args: Vec<String> }
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)] pub enum SelectError {
    #[error("no Windows executable found")] NoWin32Executable,
    #[error("no valid executable path found")] NoValidPath }
pub fn select_launch_target(games_root: &Path, game: &Game) -> Result<LaunchTarget, SelectError>;
```
Rules: plain `win32_executables()` entries are tried in API order and the first one that resolves validly wins (B7, matching the C# app); `>` entries (B6) are only a fallback when no plain entry resolves, and the chosen entry's `arguments` are passed to the stub in both cases (R03-F8). Rejected chars are C#'s `< > " \ | * ? ~` plus `:`, NUL, control chars; reject `..` substring, empty/`.` segments, trailing dot/space, reserved device names (CON PRN AUX NUL COM1-9 LPT1-9 CONIN$ CONOUT$, also with extensions), segment > 255 UTF-16 units. `>` entries (B6): strip `>`, the rest must be one valid segment; path = `games_root\by-id\<game.id>\<basename>` (`game.id` must be ASCII alphanumeric), `args` = `arguments.split_whitespace()`; plain entries split their own `arguments` the same way. Reference implementation and 45 vectors: `%TEMP%\dgf-research\r4\solution.rs`, `test-vectors.md`.

### net.rs (Worker B)
```rust
#[derive(Debug, thiserror::Error)] pub enum NetError { /* readable messages: transport, HTTP status, body read */ }
pub trait Fetcher: Send + Sync { fn get(&self, url: &str) -> Result<Vec<u8>, NetError>; }
pub struct HttpFetcher { /* ureq::Agent */ }
impl HttpFetcher { pub fn new() -> HttpFetcher; } // UA config::user_agent(), connect timeout 10 s, global 60 s, body limit 64 MiB (ureq default 10 MB would truncate the 13.4 MB catalog)
impl Fetcher for HttpFetcher {}
```
### update.rs (Worker B)
```rust
#[derive(Debug, Clone, PartialEq, Eq)] pub enum UpdateStatus { UpToDate, Available { latest: String } }
#[derive(Debug, thiserror::Error)] pub enum UpdateError { Net(#[from] NetError), Json(#[from] serde_json::Error), #[error("response has no tag_name")] MissingTag }
pub fn is_newer(latest: &str, local: &str) -> bool; // strip one leading v/V, semver compare; if either fails to parse: latest.trim() != local.trim()
pub fn check(fetcher: &dyn Fetcher, url: &str, local: &str) -> Result<UpdateStatus, UpdateError>;
```
### data_root.rs (Worker B)
```rust
#[derive(Debug, Clone, PartialEq, Eq)] pub struct DataDirs { pub root: PathBuf, pub bin: PathBuf, pub games: PathBuf, pub logs: PathBuf } // bin=root\bin, games=bin\games, logs=root\logs
#[derive(Debug)] pub struct Resolved { pub dirs: DataDirs, pub created: Vec<PathBuf>, pub fell_back: bool }
pub fn resolve(exe_dir: &Path, local_app_data: Option<&Path>) -> std::io::Result<Resolved>; // try exe_dir: create dirs + write/delete probe file in bin; on failure use local_app_data\DATA_DIR_NAME
pub fn resolve_default() -> std::io::Result<Resolved>; // current_exe() parent, env LOCALAPPDATA
```
### stub.rs (Worker C)
```rust
pub const STUB_FILE_NAME: &str = "forger-stub.exe";
pub fn ensure_stub(bin_dir: &Path, stub_bytes: &[u8]) -> std::io::Result<PathBuf>; // (re)write bin\forger-stub.exe when missing or different; temp file + rename
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Installed { Created, Updated, Existing }
#[derive(Debug)] pub struct InstallReport { pub created_dir: Option<PathBuf>, pub exe: Installed }
pub fn install_spoof_exe(stub: &Path, target: &Path) -> std::io::Result<InstallReport>; // create parent; copy when missing or different; os error 32 while replacing → Existing
```
### supervisor.rs (Worker C)
```rust
#[derive(Debug, thiserror::Error)] pub enum SpawnError { Duplicate(String), NotFound(PathBuf), AccessDenied(PathBuf), InUse(PathBuf), BadImage(PathBuf), Io(std::io::Error) } // map raw_os_error 2/3, 5, 32, 193/216
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Row { pub game_id: String, pub name: String, pub pid: u32, pub elapsed: Duration }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum Event { Exited { name: String, code: Option<i32> }, AutoStopped { name: String } }
pub struct Supervisor { /* job HANDLE, entries, auto_stop */ }
impl Supervisor {
    pub fn new() -> std::io::Result<Supervisor>; // CreateJobObjectW + JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    pub fn contains(&self, game_id: &str) -> bool;
    pub fn spawn(&mut self, game_id: &str, name: &str, exe: &Path, args: &[String]) -> Result<u32, SpawnError>; // argv: [name, args...], cwd = exe's folder, assign to job (assign failure on an already-exited child is not an error)
    pub fn set_auto_stop(&mut self, limit: Option<Duration>); // applies to running and future entries
    pub fn poll(&mut self) -> Vec<Event>; // reap exited, enforce auto-stop; call ~1 Hz
    pub fn stop(&mut self, index: usize) -> Option<String>; // kill + remove, returns name
    pub fn stop_all(&mut self);
    pub fn rows(&self) -> Vec<Row>;
    pub fn len(&self) -> usize; pub fn is_empty(&self) -> bool;
}
impl Drop for Supervisor {} // closes the job handle → kills remaining stubs
pub fn format_elapsed(d: Duration) -> String; // "HH:MM:SS", total hours (B4): 90061 s → "25:01:01"
```
Elapsed via `Instant`. Reference prototype: `%TEMP%\dgf-research\r6\harness\src\supervisor.rs`.

---

## Tasks

- [x] **T0 scaffold** (lead): workspace, toolchain pin, model/config, stub build+embed via `build.rs`, assets, fixture + goldens, plan, gates.
- [ ] **T1 Worker A** — `catalog.rs`, `search.rs`, `logging.rs`; `crates/forger-core/tests/golden_catalog.rs` asserting vs `golden_sorted_order.json` (same id set; order equals ours sorted by B8 key — document the culture diff count), `golden_search.json` (every query: same id set), `golden_games.json` `detailsText`.
- [ ] **T2 Worker B** — `spoof_path.rs`, `net.rs`, `update.rs`, `data_root.rs`; `crates/forger-core/tests/golden_paths.rs`: for each golden game with `startStatus == "ok"` our `exe_path` equals `fullExePath`; for C#-rejected games ours is `NoValidPath` or picks a `>` entry; plus `golden_fixtures.json`. HTTP tests use a fake `Fetcher`; one `#[ignore]` live test.
- [ ] **T3 Worker C** — `stub.rs`, `supervisor.rs` (unit tests incl. `golden_elapsed.json` for < 24 h), `crates/forger-stub/tests/supervisor.rs` using `env!("CARGO_BIN_EXE_forger-stub")`: spawn/alive/stop, external kill → `Exited`, auto-stop, duplicate rejected, drop(Supervisor) kills the stub.
- [ ] **T4 lead** — `forger-app`: main/app/state/theme/layout/dialogs, startup worker thread, egui_kittest wiring tests.
- [ ] **T5** — release build, packaging script, CI workflows, README/CHANGELOG.
- [ ] **T6 lead** — verification: all gates, full-dataset golden run, artifact checks, Defender scan, manual Discord checklist (owner).
