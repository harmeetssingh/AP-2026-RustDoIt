# Plan: tests for PU and Huss

`islands/gill-islands` is on `main` without its tests (PR #12 left them out).
Main §10.5 asks for explicit tests.

## Steps
1. Add `tests/pu.rs` (14), `tests/pu_scenarios.rs` (62) and `tests/huss.rs` (64),
   the versions of the review of 12 December (once-per-visit repair).
2. No change to `src/`, to `Cargo.toml` or to other crates (`proptest` is already a dev-dependency).
3. fmt, clippy, tests ×3 on `main` (Common Code `275f3b6`).
