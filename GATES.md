# Gates: Discord Game Forger port

OWNS: crates/**, tests/**, tools/**, docs/**, .github/**, Cargo.toml, Cargo.lock, README.md, CHANGELOG.md, GATES.md

Scope: Rust port of Discord Game Spoofer with approved changes B1–B12, building to one portable Windows exe.

- [x] G1: Code is rustfmt-clean
  CHECK: node tools/gate.mjs fmt
  EXPECT: GATE fmt OK
  EVIDENCE: 2026-11-27 on merge df0baa4: "GATE fmt OK"

- [x] G2: Workspace has zero clippy warnings on all targets
  CHECK: node tools/gate.mjs clippy
  EXPECT: GATE clippy OK
  EVIDENCE: 2026-11-27 on merge df0baa4: "GATE clippy OK" (-D warnings, --locked)

- [x] G3: All workspace tests pass (unit, golden-sample parity, stub/supervisor integration, UI wiring), at least 60
  CHECK: node tools/gate.mjs test
  EXPECT: GATE test OK
  EVIDENCE: 2026-11-27 on merge df0baa4: "GATE test OK passed=90" (69 core unit, 1+5 golden sample, 8 supervisor integration, 7 egui_kittest UI)

- [x] G4: Full 25,474-app dataset matches the C# golden oracle (sort set, search, details, paths)
  CHECK: node tools/gate.mjs golden-full
  EXPECT: GATE golden-full OK
  EVIDENCE: 2026-11-27 on merge df0baa4: "GATE golden-full OK passed=2"; paths: 10469 games, 10459 identical to C#, 9 no valid path, 1 no win32 (same as C#); sort: same set, 4661 positions differ by design (B8)

- [x] G5: Release exe builds, is under 9 MiB, embeds the stub and does not import VCRUNTIME140.dll
  CHECK: node tools/gate.mjs release
  EXPECT: GATE release OK
  EVIDENCE: 2026-11-27 on merge df0baa4: "GATE release OK size=8609792"; Defender MpCmdRun scan of exe, stub and a spoof copy: no threats

- [x] G6: Release app launches, loads the live catalog, starts and stops a spoof, and closing it kills all stubs (lead smoke test with screenshots/tasklist)
  EVIDENCE: 2026-11-27 tools/smoke.ps1 x3 on the final build: catalog "Loaded 25474 detectable games.", stub spawned at bin\games\<path> with the game name argument, "alive after close: False" each run; force-kill variant (DGF_SMOKE_KILL=1) also left no stub; screenshots reviewed (layout matches Form1.Designer.cs at 100% scale)

- [ ] G7: Discord client shows "Playing <game>" for a spoofed game (owner, manual)
  EVIDENCE: pending — requires the owner's Discord client
