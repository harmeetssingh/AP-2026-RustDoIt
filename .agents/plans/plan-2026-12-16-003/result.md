# Result

## Changes
- `ship/src/compute/routes.rs`: rewrote the doc comments, short and clear. No logic changed
  (checked by diffing the file with comments removed).
  - Module and `arrivals` docs explain the search: one round at a time, the wind closes one
    direction each round, waiting is allowed so a reached cell stays active while it has an
    unreached neighbour, `forbidden` only counts for the first move (round 0), rocks only if `rocks_ok`.
  - `first_step` says it walks the parents back to the link leaving the start: `Go` if that move is
    in round 0, `Wait` if later, `Arrived` for the start, `None` if not reached.
  - `time`, `route_start`, `nearest`, `Step::action` say what they return in every case.
- Added `#[cfg(test)] mod tests` with 8 tests built on `test_utils::{cell, map}`:
  - `first_step_from_start_is_arrived`
  - `route_steps_follow_open_water_neighbours`
  - `following_first_step_arrives_in_time` (wind seeds 1, 7, 42, 1234; four goals each)
  - `cell_walled_by_cliffs_has_no_time`
  - `forbidden_blocks_only_the_first_move`
  - `rocks_are_avoided_unless_rocks_ok`
  - `nearest_picks_lowest_time_then_lowest_index`
  - `route_start_gives_first_cells_in_order`

## Validation
- `cargo fmt --all --check`: pass
- `cargo test --workspace --all-targets`: all pass (18 in `rustdoit-ship`)
- `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`: pass

## Questions and answers
None. Not committed, as requested.
