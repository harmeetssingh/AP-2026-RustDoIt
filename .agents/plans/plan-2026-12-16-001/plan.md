# Plan

1. `ship/src/lib.rs`: put `#[cfg(test)]` on `mod test_utils`.
2. `ship/src/test_utils.rs`: add `cell(q, r)` and `map(radius, special)` (all Clear except `special`; panics, documented, on bad input).
3. `ship/src/memory/sea_map.rs`: rewrite comments only (no logic change), then add a `tests` module:
   - admissible cells on a radius-4 map with an island, a cliff and a rock
   - a 2-cell island has 8 berths
   - `neighbour` is symmetric and agrees with `direction`
   - `open_courses` has exactly 5 open directions for 200 rounds
   - `start` is the right corner for ids 0..6 and (0,0) for an invalid id
4. Run `cargo fmt --all`, `cargo test -p rustdoit-ship`, `cargo clippy -p rustdoit-ship --all-targets -- -W clippy::pedantic -D warnings`.
5. Commit atomically.
