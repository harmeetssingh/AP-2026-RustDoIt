# Plan: unit tests for `Brain` and `Stopwatch` (ship crate)

Branch `test/brain_stopwatch`, from `main` at `78aa5fe`.

## Ownership check

- `ship/src/bridge/stopwatch.rs`: every line by lucarchive (`git blame`).
- `ship/src/brain.rs`: 125 of 126 lines by lucarchive, 1 by TommasoCattelan.
- `ship/src/test_utils.rs`: TommasoCattelan, so it is only *used*, never edited.

Only new `#[cfg(test)] mod tests` blocks are appended at the end of the two files: no existing
line changes, so no line by another user is touched. No production behaviour changes.

## Stopwatch tests (`ship/src/bridge/stopwatch.rs`)

Constants: `NO_DEADLINE_MS = 0`, `LARGE_DEADLINE_MS` (one hour), `HALF_SHARE = 50`,
`FULL_SHARE = 100`, `OVER_FULL_SHARE`, `TINY_SLEEP` (2 ms, the only sleep); the share in
use comes from `Tuning::default().budget_percent`. Helper `budget_of(deadline, share)` gives
the expected budget with the formula of the spec (share capped at 100 %).

1. deadline 0 is expired at once, `remaining()` is zero; share 0 likewise.
2. a large deadline is not expired, `0 < remaining() <= budget share`.
3. 50 % of 1000 ms: `remaining() <= 500 ms`.
4. `unlimited()` is not expired after `TINY_SLEEP`.
5. share > 100 % is capped at the deadline; `start(u32::MAX, u32::MAX)` does not panic.
6. `remaining()` never grows (two reads around `TINY_SLEEP`), for a budget and for unlimited.
7. extra: a copy of a stopwatch shares its start (it does not restart the clock).

## Brain tests (`ship/src/brain.rs`)

Helpers: `welcome(map, wind_seed)` (same data as `test_utils::memory`: ship 0, full roster,
default params on the map radius), `brain_on(map, wind_seed)`, `one_island_sea()` (radius 4,
island 0 in the centre), `view_of(brain)` (afloat where the memory puts us),
`sunk_view(brain)`, `proposal(action, rule)`, `open_move_from_start(brain)` (a round and a
`Move` to a water neighbour of the start along a course the wind leaves open), plus
`rejected_ask_clue()` / `move_off_map()` for proposals the guard always rejects.
Constants: `WIND_SEED`, `FIRST_ROUND`, `ISLAND`, `RADIUS`, `DETERMINISM_ROUNDS`, ...

decide:
- 7 expired stopwatch → `Hold`; 8 sunk view → `Hold`; extra: position unknown to the SeaMap → `Hold`.
- 9 island to reach → not `Hold`.
- 10 `last_action` equals the returned action.
- 11 after `decide`, `state.round` and `state.position` match the view.
- 12 a rival on the first cell of the route: the brain never moves there.
- 13 two brains from the same Welcome, fed the same views (the ship moves where it chose),
  give the same actions.

first_legal (private, same module):
- 14 rejected then legal → the legal one; 15 all rejected (and empty list) → `Hold`;
- 16 the first legal one is returned unchanged even with legal ones after it.
  `mem.state.round` is set to the round of `open_move_from_start` because the guard reads it
  for the wind (commented in the test).

record_result / end of game:
- 17 `Moored` event in the current round sets `mooring` and counts the mooring (the
  `moored` flag comes from the next view, see `lookout::on_round_open`).
- 18 a result for another round does not panic and does not move `state.round`.
- 19 `send_failed`, `game_over` for every `EndReason` with `None` and with every `Outcome`.

If a test shows a real bug it stays, `#[ignore = "<reason>"]`, and goes in `result.md`.
Suspect to check: the early `Hold` returns in `decide` (sunk, unknown cell, expired) do not
update `last_action`, while `State::last_action` is documented as "Last action sent".

## Validation

`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`. One commit: `test(ship): add brain and stopwatch tests`; no push.
