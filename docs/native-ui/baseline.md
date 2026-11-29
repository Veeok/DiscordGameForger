# Native UI port: baseline (before any change)

Branch `feature/native-ui`, created from `improve/cycle1` at `1c7ed84`. Toolchain 1.93.1 (x86_64-pc-windows-msvc).

## Tests

`cargo test --workspace`: 186 passed, 0 failed, 5 ignored (61 app UI/state, 109 core unit, plus golden and supervisor suites).

## Release build (`cargo build --release`)

| Metric | Value |
|---|---|
| `DiscordGameForger.exe` | 9,010,688 bytes (stub embedded; `forger-stub.exe` is 219,648 bytes) |
| Locked crates | 411 |

## Runtime (`tools/capture.ps1`, release build)

| Metric | Value |
|---|---|
| Window visible | 344 ms |
| Catalog loaded | 2,233 ms |
| Idle CPU after load | 0 ms/s |
| Idle working set / private | 99.2 MB / 98.2 MB |
| Idle threads / handles | 13 / 529 |
| One spoof running: CPU | 1.6 ms/s |
| One spoof running: private | 98.5 MB |
| Close to exit | 116 ms |

Raw output and screenshots: `baseline/`.

## Storage audit

- `forger-core::cache`: on-disk catalog cache (`detectable.json` + ETag) with atomic replace and offline fallback.
- `forger-core::data_root`: resolves the app folders (exe folder, falling back to `%LOCALAPPDATA%`).
- Nothing stores settings, preferences, panel widths or per-game goals. `serde` and `serde_json` are already workspace dependencies (used by core).
- `image` and `png` are already in the lock file (via eframe), so PNG thumbnails need no new crate.
