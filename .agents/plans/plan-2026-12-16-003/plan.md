# Plan

1. Rewrite the doc comments in `ship/src/compute/routes.rs`, short and clear, no logic changes:
   - module doc: `arrivals` is a search one round at a time; each round the wind closes one direction;
     waiting is allowed, so a reached cell stays active and is tried again in later rounds while it
     still has an unreached neighbour; `forbidden` only applies to the first move (round 0);
     rocks are entered only if `rocks_ok`.
   - `first_step`: walks the parents back from the goal to the link that leaves the start;
     `Go` if that move happens in round 0, `Wait` otherwise.
   - every public item says what it guarantees.
2. Add `#[cfg(test)] mod tests` at the bottom, built with `test_utils::{cell, map}` and `SeaMap::new`:
   - `first_step_from_start_is_arrived`
   - `route_steps_follow_open_water_neighbours`
   - `following_first_step_arrives_in_time`
   - `cell_walled_by_cliffs_has_no_time`
   - `forbidden_blocks_only_the_first_move`
   - `rocks_are_avoided_unless_rocks_ok`
   - `nearest_picks_lowest_time_then_lowest_index`
   - `route_start_gives_first_cells_in_order`
3. Run `cargo fmt --all --check`, `cargo test -p rustdoit-ship`,
   `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`.
4. Write `result.md`. No commit.
