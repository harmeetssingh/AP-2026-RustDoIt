# Plan

1. Rewrite the doc comments in `ship/src/memory/beliefs.rs`: short, one line each, saying what each item does and guarantees. No logic changes.
2. Add `#[cfg(test)] mod tests` at the bottom:
   - helper builds a radius-4 map (`test_utils::map`, `cell`) with one island at the origin, a `SeaMap`, and `Beliefs::new(sea.admissible())`.
   - `true_clues_keep_treasure_and_never_grow_n`
   - `exclude_removes_exactly_one_candidate`
   - `impossible_clue_is_rejected_and_keeps_candidates`
   - `mark_full_and_has_clue_track_each_island`
   - `external_clue_does_not_change_candidates`
3. Run `cargo fmt --all`, `cargo test -p ship`, `cargo clippy -p ship --all-targets -- -W clippy::pedantic -D warnings`.
4. Write `result.md`. No commit.
