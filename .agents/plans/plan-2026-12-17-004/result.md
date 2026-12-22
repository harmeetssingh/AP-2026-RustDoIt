# Result: unit tests for `Brain` and `Stopwatch`

Branch `test/brain_stopwatch`, from `main` at `78aa5fe` (fetched and fast-forwarded first).
Plan directory `plan-2026-12-17-004`: `plan-2026-12-17-003` already existed for today.

## Changes

I only appended test modules. No existing line changed, so the behaviour of `Brain` and
`Stopwatch` is the same. I didn't touch the one line of `brain.rs` by TommasoCattelan or
`test_utils.rs` (also theirs): `map()` and `view()` are reused from it as they are. `cell()` is
not imported: the constant cells need a `Cell { .. }` literal because `cell()` is not `const`,
and every other cell is computed from the `SeaMap`.

### `ship/src/bridge/stopwatch.rs`: `mod tests`, 10 tests

Constants: `NO_DEADLINE_MS`, `LARGE_DEADLINE_MS` (1 h), `ONE_SECOND_MS`, `HALF_SHARE`,
`FULL_SHARE`, `OVER_FULL_SHARE`, `ZERO_SHARE`, `TINY_SLEEP` (2 ms, the only sleep), `AGES`.
The share in use is read from `Tuning::default().budget_percent`. The helper `budget_of`
computes the expected budget (share capped at 100 %).

| Case | Test |
|---|---|
| 1 | `zero_deadline_is_expired_immediately_with_nothing_remaining` |
| 1 (extra) | `zero_share_is_expired_immediately_with_nothing_remaining` |
| 2 | `large_deadline_starts_unexpired_with_at_most_the_budget_share_remaining` |
| 3 | `half_share_of_one_second_leaves_at_most_half_a_second` |
| 4 | `unlimited_is_never_expired_even_after_a_short_sleep` |
| 5 | `share_above_full_is_capped_at_the_whole_deadline`, `largest_deadline_and_share_do_not_panic` |
| 6 | `remaining_never_grows_over_time`, `unlimited_remaining_never_grows_over_time` |
| extra | `a_copy_keeps_the_original_start` (`Stopwatch` is `Copy`; a copy does not restart the clock) |

None of the assertions depends on how fast the machine is. "Not expired" always uses a
one-hour deadline, and case 3 checks only the upper bound.

### `ship/src/brain.rs`: `mod tests`, 18 tests (1 ignored)

Helpers: `welcome`, `brain_on(map, wind_seed)`, `one_island_sea()`, `fresh_brain()`,
`view_of(brain)`, `sunk_view(brain, round)`, `proposal(action, rule)`,
`water_neighbours_of_start`, `open_move_from_start(brain, round)`, `move_off_map`,
`ask_clue_unmoored`, `declare_on_start`, `decide_unhurried`, `play`, `every_outcome`.
Constants: `RADIUS`, `ISLAND`, `ISLAND_CELL`, `WIND_SEED`, `NO_DEADLINE_MS`, `FIRST_ROUND`,
`DETERMINISM_ROUNDS`, `ME`, `RIVAL`, `PROPOSAL_COST`, `TREASURE`. Helpers that can panic say
so in a `# Panics` section.

| Case | Test |
|---|---|
| 7 | `decide_holds_when_the_stopwatch_has_expired` |
| 8 | `decide_holds_when_the_view_says_the_ship_is_sunk` |
| extra | `decide_holds_when_the_ship_is_on_a_cell_the_sea_map_does_not_know` |
| 9 | `decide_acts_when_there_is_an_island_to_reach` |
| 10 | `decide_records_the_action_it_sends_in_last_action` |
| 10 (bug) | `decide_records_hold_in_last_action_when_out_of_time`: **`#[ignore]`**, see below |
| 11 | `decide_saves_the_round_and_position_of_the_view` |
| 12 | `decide_never_moves_into_a_cell_held_by_a_visible_ship` (with the rival on the route's first cell, the brain fires on it instead) |
| 13 | `decide_is_deterministic` (12 rounds: 4 moves, then `Moor`) |
| 14 | `first_legal_skips_a_rejected_proposal_and_sends_the_next` |
| 15 | `first_legal_holds_when_every_proposal_is_rejected`, `first_legal_holds_when_there_is_no_proposal` |
| 16 | `first_legal_sends_the_first_legal_proposal_unchanged` |
| 17 | `record_result_of_the_current_round_updates_the_state` |
| extra | `record_result_stores_the_rejection` |
| 18 | `record_result_for_another_round_does_not_panic_or_change_the_round` |
| 19 | `send_failed_does_not_panic`, `game_over_does_not_panic_for_any_reason_or_outcome` (3 `EndReason` × {`None`, `Declared`, `RoundCap`, `AllSunk`}) |

Notes on the real behaviour found while reading:

- Case 17: a `Moored` event sets `state.mooring` and counts the mooring in `state.islands`. It
  does **not** set `state.moored`: that flag is copied only from the next view
  (`lookout::on_round_open`). The test checks `mooring` and the count, and says this in its
  doc comment.
- Case 18: a result for another round logs a warning but is **still passed to the lookout**.
  The test checks that there is no panic and that `state.round` does not change.
- In the `first_legal` tests, `mem.state.round` is set before checking, because the guard
  reads it for the wind. A comment in each test that needs it says so.
- The spec sections in the doc comments are ones the repo code already cites (main §2.3,
  §6.1; protocol §7.1, §7.3; spec §5.9). `main.pdf` and `protocol.pdf` are not in the repo.

## Bug found (test kept, `#[ignore]`)

**`decide` does not update `state.last_action` when it returns `Hold` early.**

`State::last_action` is documented as "Last action sent". But `Brain::decide` has three early
`return Action::Hold` paths: sunk, position unknown to the `SeaMap`, and stopwatch expired.
They return before `self.mem.state.last_action = Some(action)`, so the field keeps the action
of an earlier round.

Steps to reproduce (`decide_records_hold_in_last_action_when_out_of_time`):

1. Build a brain on a radius-4 sea with one island in the centre, wind seed 7.
2. Round 1: `decide` with an unlimited stopwatch. It returns `Move { to: (3, 0) }`.
3. Round 2: `decide` with `Stopwatch::start(0, budget_percent)`. It returns `Hold`.
4. `state.last_action` is still `Some(Move { to: (3, 0) })`; expected `Some(Hold)`.

`cargo test -p rustdoit-ship --lib brain::tests::decide_records_hold_in_last_action_when_out_of_time -- --ignored`
fails with `left: Some(Move { to: Cell { q: 3, r: 0 } })`, `right: Some(Hold)`.

Impact today: low. The only reader is `lookout::on_round_result`, which looks for
`Some(Action::Moor { .. })` after a `NoBerth` / `IslandRefused` rejection, and a `Hold` cannot
get those. But the field breaks its documented contract, and any future reader (logbook, crew)
would see a stale action. A possible fix, not applied: write `last_action` before each early
return, or put the early checks in a helper whose result goes through the single write.

## Validation

- `cargo fmt --all -- --check`: passes.
- `cargo clippy --workspace --all-targets -- -D warnings`: passes. I also ran it with
  `-W clippy::pedantic`, as CI does: passes. One `range_plus_one` error in `play` was fixed
  by iterating over offsets.
- `cargo test --workspace`: passes. The ship lib has 146 passed and 2 ignored (mine plus one
  that was already there).
- The 27 new tests ran 20 times in a row with no failure.
- The ignored test was run with `--include-ignored` and fails as described above.
- To check that cases 12 and 13 are not passing trivially, I printed what the brain chose
  (temporary prints, removed): `Bombard { target: ShipId(1) }` with the rival in the way, and
  a 12-round sequence of 4 `Move`s then `Moor`.

## Questions and answers

No questions were asked during this conversation, and none were answered.
