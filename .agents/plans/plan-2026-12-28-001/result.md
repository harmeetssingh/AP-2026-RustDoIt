# Result: integration tests

## Changes
- New `admiralty/tests/games.rs` (3 tests, 80 games: 10 seeds × 2 modes × 2
  fleets, plus 2 × 2 games for reproducibility).
- No change to `admiralty/src/`, `Cargo.toml` or the other tests (the
  dev-dependencies on `rustdoit-chart` and `rustdoit-ship` are already on `main`, #62).

## Validation
- `cargo fmt --all --check`: ok
- `cargo clippy -p admiralty --all-targets -- -D warnings`: ok
- `cargo test -p admiralty`: 97 passed, 3 runs in a row, on `main` at
  `1092a0b` (Common Code `ab2cbfa`). `games.rs` takes about 40 s in debug.
- Every game ended with an outcome, within the round cap, and replayed exactly.

## Questions and answers
-- Q: Check whether these tests are complete and efficient, find bugs and comment.
- The review was done with the help of Claude (AI assistant).
- Open: the bought Ships (`bought-ships`, 2 of 6 so far) join `fleets()` once merged.
