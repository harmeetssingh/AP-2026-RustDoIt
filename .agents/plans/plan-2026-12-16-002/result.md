# Result

## Changes
- `ship/src/memory/beliefs.rs`: rewrote all doc comments to be short and say what each item does and guarantees (e.g. `add_island_clue` returns `false` and keeps candidates when nothing matches, but still stores the clue; `new` expects sorted input because `contains` bisects). No logic changed.
- Added `#[cfg(test)] mod tests` with 5 tests, built on a radius-4 map with one island at the origin (`test_utils::{cell, map}`), `SeaMap`, and `Beliefs::new(sea.admissible())`:
  - `true_clues_keep_treasure_and_never_grow_n`
  - `exclude_removes_exactly_one_candidate`
  - `impossible_clue_is_rejected_and_keeps_candidates`
  - `mark_full_and_has_clue_track_each_island`
  - `external_clue_does_not_change_candidates`

## Validation
- `cargo fmt --all --check`: pass
- `cargo test -p rustdoit-ship`: all pass
- `cargo clippy -p rustdoit-ship --all-targets -- -W clippy::pedantic -D warnings`: pass

## Questions and answers
None. Not committed, as requested.
