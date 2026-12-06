# Gates: native UI 1:1 parity (feature/native-ui)

OWNS: crates/forger-app/**, crates/forger-core/src/model.rs, crates/forger-core/src/catalog.rs, tools/capture.ps1, tools/parity-check.mjs, docs/native-ui/**, docs/superpowers/plans/2026-11-30-native-ui-parity.md

Scope: native UI parity audit follow-up. Evidence is for `feature/native-ui` at `6bf1989` unless noted.

- [x] G1: Foundation exists (Inter faces, tokens API, genres, component files)
  CHECK: node tools/parity-check.mjs foundation
  EXPECT: PARITY-FOUNDATION-OK
  EVIDENCE: PARITY-FOUNDATION-OK (three Inter faces)

- [x] G2: No colour literals outside ui/tokens.rs
  CHECK: node tools/parity-check.mjs palette
  EXPECT: PARITY-PALETTE-OK
  EVIDENCE: PARITY-PALETTE-OK

- [ ] G3: Whole workspace test suite passes on the final code
  CHECK: cargo test --workspace
  EXPECT: test result: ok
  EVIDENCE: Full suite at `58d95bf`: 431 passed, 0 failed, 5 ignored. Final workspace run at `6bf1989`: 415 passed, 0 failed, 5 ignored, 19 process-launch cases excluded.

- [x] G4: Clippy is clean with warnings denied
  CHECK: cargo clippy --workspace --all-targets -- -D warnings
  EXPECT: Finished
  EVIDENCE: `cargo clippy --workspace --all-targets -- -D warnings` exited zero.

- [x] G5: Screenshots, side-by-side comparison and results report exist
  CHECK: node tools/parity-check.mjs artifacts
  EXPECT: PARITY-ARTIFACTS-OK
  EVIDENCE: PARITY-ARTIFACTS-OK checks the original artifact set. `tools/compare.ps1` additionally generated eight offline fixture pairs per theme in `parity/after-audit/`.

- [ ] G6: Live visual parity and every visible audit row rechecked
  EVIDENCE: Reviewed portrait p1–p6, wide populated and wide loading in both themes using offline fixtures. This does not verify native window interaction, asynchronous thumbnails, or every audit row; see results.md for rendering differences.

- [ ] G7: Idle CPU 0 ms/s and one-game CPU at or near baseline (1.6 ms/s) in the final live capture
  EVIDENCE: Not remeasured. Historical results below the audit evidence in results.md do not satisfy this gate.
