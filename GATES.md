# Gates: Discord Game Forger port

OWNS: crates/**, tests/**, tools/**, docs/**, .github/**, Cargo.toml, Cargo.lock, README.md, CHANGELOG.md, GATES.md

Scope: Rust port of Discord Game Spoofer with approved changes B1–B12, building to one portable Windows exe.

- [ ] G1: Code is rustfmt-clean
  CHECK: node tools/gate.mjs fmt
  EXPECT: GATE fmt OK
  EVIDENCE: pending

- [ ] G2: Workspace has zero clippy warnings on all targets
  CHECK: node tools/gate.mjs clippy
  EXPECT: GATE clippy OK
  EVIDENCE: pending

- [ ] G3: All workspace tests pass (unit, golden-sample parity, stub/supervisor integration, UI wiring), at least 60
  CHECK: node tools/gate.mjs test
  EXPECT: GATE test OK
  EVIDENCE: pending

- [ ] G4: Full 25,474-app dataset matches the C# golden oracle (sort set, search, details, paths)
  CHECK: node tools/gate.mjs golden-full
  EXPECT: GATE golden-full OK
  EVIDENCE: pending

- [ ] G5: Release exe builds, is under 9 MiB, embeds the stub and does not import VCRUNTIME140.dll
  CHECK: node tools/gate.mjs release
  EXPECT: GATE release OK
  EVIDENCE: pending

- [ ] G6: Release app launches, loads the live catalog, starts and stops a spoof, and closing it kills all stubs (lead smoke test with screenshots/tasklist)
  EVIDENCE: pending

- [ ] G7: Discord client shows "Playing <game>" for a spoofed game (owner, manual)
  EVIDENCE: pending
