# Result

## Changes
- `ship/src/crew/navigator.rs`: added `#[cfg(test)] mod tests` at the bottom (1318 lines, only
  additions: `git diff` shows no removed or changed line, so the Navigator's code and the line
  written by another user, the module doc, are untouched).
- `ship/src/test_utils.rs`: not modified; `cell`, `map`, `memory` are reused. `view` is not
  needed, because the State is built by setting its fields directly, as asked.

### Helpers in the test module
- Asking: `arrivals_at` (as `Brain::decide`: from `mem.here()`, `mem.horizon()`, visible ships
  forbidden on the first move, rocks as in the tuning), `propose_at(nav, mem, round)` (unlimited
  `Stopwatch`), `propose_fresh(mem, round)`, `voyage`/`voyage_to` (nearest berth other than our
  cell), `first_round` + `all_open` (pick a round where the needed courses are open).
- Reading: `proposal_with(rule, &ps)`, `tour_island(&ps)`, `move_with(rule, &ps)`.
- Situation: `place_ship`, `moored_at`, `cast_off`, `waiting_for`, `hit_by`, `ship_in_sight`,
  `last_seen`, `seen_waits`, `refused_until`, `give_clue`, `any_clue`, `pinpoint_clue`,
  `mark_full`, `hull_for`.
- Maps and memories: `one_island`, `two_islands`, `walled_island`, `memory_with_params`,
  `memory_with_bombard_range`. Scenario helpers: `target_after_saving`, `waiting_without_a_clue`,
  `waiting_with_a_clue`, `moored_with_rival_in_range`, `assert_casts_off`, `escape_from_east`,
  `towards_with_rival`, `with_a_done`, `tour_cost_to_b`, `situations`, `reason_fits_rule`.
- Named constants for every value (`RADIUS`, `SEED`, `SEEDS`, `ROUND`, `LAST_ROUND`,
  `MOOR_AND_ASK`, `LONG_WAIT`, `WAIT_LEFT`, island ids and cells, rival ids and cells); game
  numbers are read from `mem.sea_map.params()` / `mem.tuning`.

### Tests (50; case numbers of the prompt)
Island tour
1. `tour_heads_for_the_island_with_the_earliest_berth_given_the_wind` (16 seeds; also checks
   that more than one island wins across seeds, so the wind really decides)
2. `moor_is_proposed_only_from_a_berth_of_the_island`
3. `islands_without_a_clue_come_before_islands_with_a_partial_clue`
4. `no_island_on_the_map_means_no_proposal`
5. `tour_keeps_its_target_when_another_island_saves_one_round`,
   `tour_keeps_its_target_when_another_island_saves_exactly_two_rounds` (**ignored, bug**),
   `tour_switches_target_when_another_island_saves_more_than_two_rounds`
6. `moored_tour_never_proposes_moor_from_our_own_cell` (cell shared by two islands' berths)
7. `paused_island_is_skipped_until_its_pause_ends`
8. `unreachable_island_is_never_chosen` (island walled in by cliffs)
9. `to_island_reports_the_voyage_not_the_total_cost`
10. `confirmed_island_waits_behind_unconfirmed_ones_then_returns_as_last_resort`,
    `confirmed_island_is_not_revisited_when_one_candidate_is_left`

At the island
11. `moored_without_a_clue_asks_for_one`
12. `after_a_wait_it_holds_until_ask_from_round_then_asks_again`
13. `confirming_ask_clue_is_sent_even_with_rivals_in_sight`
14. `long_wait_without_a_clue_leaves_for_an_island_under_half_the_wait`,
    `short_wait_without_a_clue_keeps_the_ship_at_the_island` (exact boundary `2 × cost`)
15. `last_resort_keeps_confirming_until_the_clue_is_full`
16. `refused_island_is_paused_until_retry_from`
17. `confirming_ask_clue_is_sent_once_while_a_new_island_is_left`
18. `full_clue_needs_no_more_work_at_the_island`
19. `with_a_clue_a_long_wait_is_left_for_a_cheaper_island`,
    `with_a_clue_the_wait_is_kept_when_no_island_is_cheaper`,
    `with_a_clue_a_wait_within_confirm_wait_max_is_kept`

Defence and escape
20. `moored_and_hit_casts_off_when_the_hull_cannot_last_until_the_clue`
21. `moored_with_the_clue_in_hand_casts_off_under_fire`
22. `escape_moves_away_from_the_shooter` (16 seeds)
23. `no_defence_or_escape_without_a_hit_even_beside_a_rival`
24. `moored_and_hit_stays_when_one_rival_cannot_sink_us_before_the_clue`
25. `two_rivals_in_range_always_cast_off`
26. `a_hit_two_rounds_ago_triggers_neither_defence_nor_escape`
27. `escape_runs_from_the_shooters_last_sighting`,
    `escape_from_an_unseen_shooter_runs_from_the_ships_in_sight` (also: nobody in sight → no escape)
28. `no_escape_or_defence_without_a_free_neighbour`
- extra: `rival_beyond_the_alert_radius_does_not_make_us_cast_off`

move_away
29. `no_proposal_ever_moves_against_the_wind` (16 seeds × 12 rounds × 7 situations)
30. `escape_never_enters_a_rock_or_a_ship`
31. `move_away_picks_the_farthest_free_neighbour`,
    `move_away_breaks_a_tie_by_hiding_from_the_threats` (setup checked with `visible`),
    `move_away_breaks_a_full_tie_by_the_lowest_index`

towards
32. `ship_on_the_next_two_route_cells_and_in_range_is_shot`
33. `ship_on_the_route_out_of_range_is_not_shot` (`bombard_range` 1),
    `ship_beyond_the_next_two_route_cells_is_not_shot` (`bombard_range` 10, rival on 3rd cell)

estimate_wait
34. `estimated_wait_is_the_last_wait_seen_at_that_island`
35. `estimated_wait_is_the_mean_of_the_first_waits_seen_elsewhere`
36. `estimated_wait_defaults_to_a_quarter_of_the_round_cap_per_island`

General
37. `no_proposal_when_our_position_is_not_water`
38. `same_memory_and_rounds_give_the_same_proposals_on_two_navigators`
39. `every_proposal_has_a_cost_and_a_reason_matching_its_rule` (also checks all four rules occur)

## Bug found (test kept with `#[ignore]`, not fixed)
**Target switch on a saving of exactly 2 rounds.** The doc of `Navigator::tour` (and the task)
say the current target "is kept unless another saves more than 2 rounds". The code keeps the
old target only if `best.0.saturating_add(2) > old.0`, so when the best island costs exactly 2
rounds less (`best + 2 == old`) the condition is false and the tour switches.

Steps to reproduce (`tour_keeps_its_target_when_another_island_saves_exactly_two_rounds`):
1. Map radius 5, island A at (3, 0), island B at (-3, 0); our ship at (0, 0), seed 7, round 10.
2. Waits seen: A `[0]`, B `[20]`. `propose` → the tour heads for A (target = A).
3. Same Navigator, same round. Waits seen: A `[20]`, B `[20 + voyage(A) − voyage(B) − 2]`, so
   B costs exactly 2 rounds less than A.
4. `propose` → the tour heads for B (expected: A).

Run with `cargo test -p rustdoit-ship --lib navigator -- --ignored`: fails with
`left: Some(IslandId(1)), right: Some(IslandId(0))`. A one-character fix would be `>=` in place
of `>` (or change the doc to "2 rounds or more"); left to the author, as asked.

## Notes on behaviour the tests pin down
- The default estimated wait uses `params.island_count` (8 by default), not the number of
  islands on the map.
- Mooring defence ignores a shooter outside `bombard_range + alert_extra`: hit by an unseen or
  far ship while moored, the ship stays (covered by the extra test).

## Validation
- `cargo fmt --all -- --check`: pass (`cargo fmt --all` reformatted only the new test module).
- `cargo clippy --workspace --all-targets -- -D warnings`: pass (pedantic lints are denied in
  the workspace).
- `cargo test --workspace`: pass; navigator tests 49 passed, 1 ignored (the bug above). The other
  ignored test in the workspace (`our_ship_plays_on_the_bench_without_panicking`) was already there.
- Sanity check that the tests catch regressions: on a scratch copy, these one-line changes to
  `navigator.rs` each made at least one test fail; the file was restored afterwards (checked
  with `diff`): older hits counting as recent, `move_away` ignoring visibility, defence ignoring
  the number of threats, the "half the wait" rule turned into "the whole wait", confirming on
  every round, `estimate_wait` ignoring the last wait.

## Questions and answers
None: no questions were asked during the conversation.
