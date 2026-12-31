# Result: digging module for treasure declaration routing

## Changes

### `ship/src/compute/digging.rs`

- Created the `digging` module to determine the optimal visiting order for the last candidate treasure cells (`best_order` and `evaluate_order`).
- Implemented `best_order(from_here, between)`:
  - Handles the base case (`k == 0`) and generates all permutations for `k <= 3` (in lexicographical order) plus an iterative fallback for `k > 3`.
  - Selects the permutation minimizing `(unreachable_steps, total_sum)` with lexicographical tie-breaking.
- Implemented `evaluate_order(order, from_here, between)`:
  - Tracks unreachable steps (`u32::MAX`) and accumulates discovery rounds using saturating arithmetic (`saturating_add`) to prevent overflow.
- Added unit tests and a `proptest` property test:
  - `empty_and_single_candidate`: checks `k == 0` and `k == 1`.
  - `unreachable_candidate_goes_last_without_overflow`: verifies unreachable cells are pushed last without overflowing.
  - `tie_breaks_lexicographically`: verifies deterministic ordering on ties.
  - `matches_brute_force_up_to_three`: compares `best_order` against a brute-force reference for `k` in `0..=3`.

## AI-generated parts

- Unit tests and `proptest` suite (`#[cfg(test)] mod tests`).

## Validation

- Unit tests and property tests are in place inside `ship/src/compute/digging.rs`.