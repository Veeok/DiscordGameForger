# Gates: native UI 1:1 parity (feature/native-ui)

OWNS: crates/forger-app/**, crates/forger-core/src/model.rs, crates/forger-core/src/catalog.rs, tools/capture.ps1, tools/parity-check.mjs, docs/native-ui/**, docs/superpowers/plans/2026-11-30-native-ui-parity.md

Scope: The egui app is a 1:1 copy of the OpenDesign prototype (plan: docs/superpowers/plans/2026-11-30-native-ui-parity.md), all tests pass, metrics are re-measured and reported.

- [ ] G1: Foundation exists (Inter faces, tokens API, genres, component files)
  CHECK: node tools/parity-check.mjs foundation
  EXPECT: PARITY-FOUNDATION-OK
  EVIDENCE: pending

- [ ] G2: No colour literals outside ui/tokens.rs
  CHECK: node tools/parity-check.mjs palette
  EXPECT: PARITY-PALETTE-OK
  EVIDENCE: pending

- [ ] G3: Whole workspace test suite passes
  CHECK: cargo test --workspace
  EXPECT: test result: ok
  EVIDENCE: pending

- [ ] G4: Clippy is clean with warnings denied
  CHECK: cargo clippy --workspace --all-targets -- -D warnings
  EXPECT: Finished
  EVIDENCE: pending

- [ ] G5: Screenshots, side-by-side comparison and results report exist
  CHECK: node tools/parity-check.mjs artifacts
  EXPECT: PARITY-ARTIFACTS-OK
  EVIDENCE: pending

- [ ] G6: Visual parity judged against docs/native-ui/reference/prototype/p1-p5 in light and dark (controller review of compare.png and live app)
  EVIDENCE: pending

- [ ] G7: Idle CPU 0 ms/s and one-game CPU at or near baseline (1.6 ms/s) in the final capture
  EVIDENCE: pending
