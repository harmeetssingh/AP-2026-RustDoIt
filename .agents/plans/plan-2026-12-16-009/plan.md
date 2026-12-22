# Plan

1. Rewrite the doc comments in `ship/src/lookout.rs`, short and clear, no logic changes:
   module doc (the only writer of memory, two entry points per round), `on_round_open`,
   `on_round_result`, `event_received`.
2. Add two helpers to `ship/src/test_utils.rs`:
   - `memory(map, wind_seed)`: `Memory` of ship 0, roster of all six ships,
     `Params::default()` with the map radius, `Tuning::default()`.
   - `view(position, moored, others)`: `ShipView` of ship 0 afloat with hull `VIEW_HULL`,
     ship 0 at `position` and the other ships at their cells. Positions are a small
     `Positions([Option<Cell>; 6])` struct that implements `KeyedSource`.
3. Add `#[cfg(test)] mod tests` at the bottom of `lookout.rs`:
   - `round_open_copies_view_and_saves_sightings`
   - `older_round_is_ignored`
   - `not_moored_clears_mooring_and_wait`
   - `respond_adds_clue_to_beliefs`
   - `wait_sets_pending_wait`
   - `nothing_more_marks_island_full`
   - `refused_adds_refusal_and_sets_retry_from`
   - `moored_sets_mooring_and_counts_it`
   - `declared_cell_leaves_candidates`
   - `fired_at_us_sets_hit_by`
   - `sunk_of_us_sets_sunk`
   - `letter_and_loot_go_to_externals`
   - `no_berth_after_moor_adds_refusal`
4. Run `cargo fmt --all --check`, `cargo test --workspace --all-targets`,
   `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`.
5. Write `result.md`. No commit.
