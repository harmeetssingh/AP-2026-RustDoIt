# Result

## Changes

- `ship/src/crew/gunner.rs`, comments: new doc comment on `propose` that says when it shoots, the
  other comments made clearer. The code is unchanged.
- `ship/src/crew/gunner.rs`, new `mod tests` with 6 tests, on a radius 4 map with one island:
  - `shoots_a_still_rival_that_one_shot_sinks`
  - `no_shot_if_hull_is_unknown_or_too_high`
  - `no_shot_the_first_time_we_see_the_rival`
  - `no_shot_if_we_are_not_waiting` (no wait, wait over, not moored)
  - `no_shot_if_the_rival_is_out_of_range`
  - `picks_the_lowest_hull_then_the_lowest_id`

## Notes

- The docs say "should sink", not "surely sinks": `Repaired` names no ship, so we never learn that
  a rival repaired and the hull we know can be too low.
- `bombard_damage` is 1 by default, so the lowest hull test uses hulls 1 and 0.
- Not tested, because not asked: the ally is skipped, a rival that moved is not shot.

## Validation

- `cargo fmt --all --check`: pass
- `cargo test -p rustdoit-ship`: pass
- `cargo clippy -p rustdoit-ship --all-targets -- -W clippy::pedantic -D warnings`: pass
- Broke the conditions of `propose` one at a time: each time a gunner test failed. Code restored.

## Questions and answers

None. Not committed, as requested.
