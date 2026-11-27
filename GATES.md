# Gates: Discord Game Forger port

OWNS: crates/**, tests/**, tools/**, docs/**, .github/**, Cargo.toml, Cargo.lock, README.md, CHANGELOG.md, GATES.md

Scope: Rust port of Discord Game Spoofer with approved changes B1–B12, building to one portable Windows exe.

- [x] G1: Code is rustfmt-clean
  CHECK: node tools/gate.mjs fmt
  EXPECT: GATE fmt OK
  EVIDENCE: automatic-evidence=v1; definition-sha256=f60d9332298f3ed56c2f0e8d0c11c0d6215fec4beca11c0de6d2ce4ee17fbe49; exit=0; EXPECT=matched; output-sha256=5b423304488442ffd94f1d589cfa565246de6698365e2725a1208e3212b3880c; output-bytes=12; shell=C:\WINDOWS\system32\cmd.exe; cwd=C:\Users\user\Desktop\VS Projects\DiscordGameForger; path=5a069fe519bf/61 entries

- [x] G2: Workspace has zero clippy warnings on all targets
  CHECK: node tools/gate.mjs clippy
  EXPECT: GATE clippy OK
  EVIDENCE: automatic-evidence=v1; definition-sha256=3ca6cd2db87c5837367f267d1449a3e69bbbf12f617d6e6b18847152fb6dd8c4; exit=0; EXPECT=matched; output-sha256=2024f1e4dd3230d4fa74ef15f1b2a45357eaa9f69fa758d14f0946abce803ebd; output-bytes=15; shell=C:\WINDOWS\system32\cmd.exe; cwd=C:\Users\user\Desktop\VS Projects\DiscordGameForger; path=5a069fe519bf/61 entries

- [x] G3: All workspace tests pass (unit, golden-sample parity, stub/supervisor integration, UI wiring), at least 60
  CHECK: node tools/gate.mjs test
  EXPECT: GATE test OK
  EVIDENCE: automatic-evidence=v1; definition-sha256=265f45298cbe00af324935d4451e799d364dd518c7eac795b27769d3d00877de; exit=0; EXPECT=matched; output-sha256=bf83b15b1494035e2acc4f80d60fc15e1678e25be121ee3829c0db0c2dc0a251; output-bytes=23; shell=C:\WINDOWS\system32\cmd.exe; cwd=C:\Users\user\Desktop\VS Projects\DiscordGameForger; path=5a069fe519bf/61 entries

- [x] G4: Full 25,474-app dataset matches the C# golden oracle (sort set, search, details, paths)
  CHECK: node tools/gate.mjs golden-full
  EXPECT: GATE golden-full OK
  EVIDENCE: automatic-evidence=v1; definition-sha256=6348c094ac61f34f1d55b83b062e7ab4a12e75b3545c796dfc4ff6b5b629f581; exit=0; EXPECT=matched; output-sha256=ae2658b59836bd8931842948b01b31996d437bd542d081228bb750b8ed5841d3; output-bytes=29; shell=C:\WINDOWS\system32\cmd.exe; cwd=C:\Users\user\Desktop\VS Projects\DiscordGameForger; path=5a069fe519bf/61 entries

- [x] G5: Release exe builds, is under 9 MiB, embeds the stub and does not import VCRUNTIME140.dll
  CHECK: node tools/gate.mjs release
  EXPECT: GATE release OK
  EVIDENCE: automatic-evidence=v1; definition-sha256=8dd9336f6436edb098f389fb733bafb1aab334be39c34eb495f972983a50ea70; exit=0; EXPECT=matched; output-sha256=167a4817746a79f748e8bf4f7dd327e561dcbe3f8e2afbcf7b32b0b08fef9450; output-bytes=29; shell=C:\WINDOWS\system32\cmd.exe; cwd=C:\Users\user\Desktop\VS Projects\DiscordGameForger; path=5a069fe519bf/61 entries

- [x] G6: Release app launches, loads the live catalog, starts and stops a spoof, and closing it kills all stubs (lead smoke test with screenshots/tasklist)
  EVIDENCE: 2026-11-27 tools/smoke.ps1 x3 on the final build: catalog "Loaded 25474 detectable games.", stub spawned at bin\games\<path> with the game name argument, "alive after close: False" each run; force-kill variant (DGF_SMOKE_KILL=1) also left no stub; screenshots reviewed (layout matches Form1.Designer.cs at 100% scale)

- [x] G7: Discord client shows "Playing <game>" for a spoofed game (owner, manual)
  EVIDENCE: 2026-11-27 owner test of the release build: Discord user panel showed playing "Where Winds Meet" (owner screenshot) after Start in Discord Game Forger
