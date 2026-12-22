# Plan

Goal: unit tests for `ship/src/crew/navigator.rs` in a `#[cfg(test)] mod tests` at the bottom of
the file. No change to the Navigator's code, no change to `test_utils.rs` (not mine).

## Ownership check
- `navigator.rs`: 290 of 291 lines by lucarchive (me); line 1 (module doc) by TommasoCattelan.
  Appending a module at the bottom does not touch any existing line.
- `test_utils.rs`: reused as is (`cell`, `map`, `memory`); not modified.

## Facts the tests rely on (read from the code)
- `memory()` uses `Params::default()` with only the radius changed: `bombard_range` 2,
  `bombard_damage` 1, `hull_strength` 3, `round_cap` 200, `island_count` 8, `vision_range` 6.
  Tests read these through `mem.sea_map.params()`, never as literals.
- Tour cost = voyage + 2 (`Moor` + `AskClue`) + `estimate_wait`. `estimate_wait` is controlled
  per island with `state.islands[i].waits`, which makes costs exact in the tests.
- Target stickiness in code: keep old if `best + 2 > old`, i.e. switch when the saving is `>= 2`.
  The doc (and the task) say "unless another saves *more than* 2 rounds": a saving of exactly 2
  should keep the target. Expect a test for this boundary to fail → keep it with `#[ignore]` and
  report it in `result.md` (after confirming by running it).
- Ship 0 starts at corner `(R, 0)`; tests place the ship with `place_ship`.
- Custom `Params` (other `bombard_range`) need `Memory::new` with a custom `ShipWelcome`: a small
  helper `memory_with_params` in the test module.

## Helpers (inside the test module)
- `propose_at(nav, mem, round)`: arrivals from `mem.here()` (fallback index 0 when off water,
  never read then), horizon `mem.horizon()`, forbidden = visible ships' cells, `rocks_ok` =
  `!tuning.rocks_forbidden` (same as `Brain::decide`), unlimited `Stopwatch`, `propose`.
- `arrivals_at(mem, round)`, `voyage(mem, round, island)` (nearest berth time excluding `here`,
  as `best_new_island` and the moored tour do), `first_open_round(mem, dirs)`.
- State setters: `place_ship`, `moored_at`, `waiting_for`, `hit_by`, `ship_in_sight`,
  `last_seen`, `seen_waits`, `refused_until`, `give_clue`, `any_clue`, `pin_treasure`,
  `mark_full`, `set_hull`.
- Queries: `proposal_with(rule, &ps)`, `tour_island(&ps)`, `moves(&ps)`.

## Tests (one per case of the prompt, grouped by section)
Island tour (1–10), at the island (11–19), defence and escape (20–28), move_away (29–31),
towards (32–33), estimate_wait (34–36), general (37–39). Each test: doc comment with the rule
(and the spec section when there is one: main §5.5 for defence/escape, protocol §4 for wind),
setup → situation → expected proposals. Wind-dependent tests loop over fixed seeds or pick a
round where the needed courses are open, with a comment.

## Validation
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`

## Commit
Branch `test/navigator`, conventional commits: the test module (`test(ship): add navigator tests`)
and the plan files (`docs: ...`). No push, no PR.
