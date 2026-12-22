# Result

- `ship/src/bridge/guard.rs`: `Discard` (16 variants of spec v1.5 §5.9), `check`, `check_mail`, 24 tests
  (22 unit tests + 2 proptests). No `#[ignore]`: the real `SeaMap` is on `main`.
- Validation: with the contract stubs in `contratto-per-tommaso-e-luca/` on top of `main` e06a7a8,
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`
  and `cargo test --workspace --all-targets` pass.
- The PR waits for `Memory`, `State`, `Beliefs::contains` and `Tuning::rocks_forbidden` on `main`.

## Review (2026-12-16, on main fd4c46e)
- Mail text is now cut to 256 characters, not 256 bytes: the Common Code counts
  `chars()` (ShipToAdmiralty, `text.chars().nth(MAX_CHARACTERS)`), so the old byte cut
  kept only 128 accented characters or 64 emoji. Test updated: 300 "è" become 256.
- Unknown position (our cell not in the SeaMap) now gives `Sunk` for every action but
  Hold, not only for Moor and Declare: before, a Move or a Bombard computed from a wrong
  position could pass. New asserts in `unknown_position_is_treated_as_sunk`.
- Checked against spec v1.5 §5.9 (order of checks), protocol (Rejection, limits 3/4/256,
  visible()) and AGENTS.md (doc comments, no undocumented panics): no other changes.
- Validation: fmt, clippy pedantic on the workspace, cargo test --workspace: all green;
  guard 24 tests ok.
