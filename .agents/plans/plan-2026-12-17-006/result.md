# Result
- `ship/tests/real_islands.rs`: real_islands_many_seas, real_islands_no_wasted_rejections,
  real_islands_deterministic, real_islands_with_a_rival, helpers_build_one_real_island_per_test_island.
- Seeds 1-10 all won, 71 to 130 rounds; no AgainstTheWind, NotANeighbour or NotMoored rejection.
- A wrong `Declare` is allowed: digging (2-3 candidates) is declaring (§5.5).
- Validation on main 7e8504d: fmt, clippy pedantic, cargo test --workspace: all green.

## Review
- Checked against spec v1.5 §5.13 (D5 steps 1-3, the four tests), AGENTS.md: complete.
- Extra check, not committed: seeds 11-60, with and without the rival, all won, no late
  round, no AgainstTheWind / NotANeighbour / NotMoored rejection.
- Doc of `water_near_an_island`: call it before `with_real_islands` (no clone after).
