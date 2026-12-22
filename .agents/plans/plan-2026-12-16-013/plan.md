# Plan: Digger docs and tests

1. `ship/src/crew/digger.rs`: rewrite the doc comments, short and clear. `propose` says when the
   Digger proposes: one candidate (sprint, declare on it), 2 to `dig_max` (order of `best_order`),
   otherwise nothing. No logic change.
2. Add a `tests` module at the bottom. Setup: `test_utils::memory` and `map` (radius 5, open sea),
   candidates set with `Beliefs::new`, routes from `arrivals` at `mem.here()`, `Context` with
   `Stopwatch::unlimited`.
3. Tests, one per case:
   - many candidates: no proposal
   - one candidate, on it: `Declare`, `Rule::Declare`
   - one candidate, far: `Move` or `Hold`, `Rule::Sprint`, cost = route time
   - on one of 2 candidates: `Declare`, `Rule::Dig`
   - 3 candidates, not on them: `Rule::Dig`, action = `towards` one candidate
   - one candidate walled by cliffs: no proposal
   Empty checks with `assert_eq!(…len(), 0)`.
4. Run `cargo fmt --all`, `cargo test`, `cargo clippy --all-targets -- -W clippy::pedantic -D warnings`
   on the user's machine. No commit.
