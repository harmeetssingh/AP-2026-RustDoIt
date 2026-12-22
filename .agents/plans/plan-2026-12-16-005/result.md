# Result

## Changes
- Files renamed per spec v1.5: `ship/tests/banco/mod.rs` -> `ship/tests/bench/mod.rs`,
  `ship/tests/banco_prova.rs` -> `ship/tests/bench_test.rs`. All types, fields and
  methods use the names of §5.11 (`TestSea`, `TestIsland`, `MatchResult`, `simple`,
  `generate`, `play`, `weak`, `full_wait`, `closed_every`, `lying_mail`, `late`, ...).
- Bugs fixed:
  1. `GameOver` at the round limit carried `outcome: None`; the protocol says a ship still
     playing is told everything. It now carries `Outcome::RoundCap { ranking }`.
  2. The `Welcome` sent `round_cap` = 300 (default) while the match stopped at
     `round_max`; the ship planned for the wrong end. It now sends `round_cap = round_max`.
  3. `Bombard` on a still ship already sunk gave `NotVisible`; the protocol has
     `TargetHasSunk` for that case.
- Added `TestSea::with_real_islands`: `can_moor`/`moor` on `Moor` (`Refused` ->
  `IslandRefused`, `NoBerth` -> `NoBerth`), `repair_hull` and `ask_history` after a
  successful mooring (events `Repaired`, `Visitors`), `ask_clue` on `AskClue`,
  `leave_berth` when the ship sails, `round_advance` at the end of every round in id order.
- Magic numbers moved to named constants; comments in English.

## Validation
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`
  and `cargo test --workspace --all-targets` pass on `main` 6750a61 (Common Code 275f3b6).
- Bench tests: 26 pass, 1 ignored (`our_ship_plays_on_the_bench_without_panicking`,
  until `bridge::sail` is written).

## Questions and answers
- Q: Italian or English comments? A: English, like the rest of the repo and the v1.5 names.
