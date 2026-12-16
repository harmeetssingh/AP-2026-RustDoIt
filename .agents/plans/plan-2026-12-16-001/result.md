# Result

## Changes
- `ship/src/lib.rs`: `mod test_utils` is now `#[cfg(test)]`.
- `ship/src/test_utils.rs`: `cell(q, r)` and `map(radius, special)` (all Clear except `special`; panics if a special cell is off the map, first entry wins on duplicates).
- `ship/src/memory/sea_map.rs`: comments rewritten (module, types, fields, `new` steps, every accessor; explains why admissible skips coast and corners). No logic changes. Added 5 unit tests:
  admissible cells (radius 4, island + cliff + rock), 2-cell island has 8 berths,
  neighbour symmetry + `direction` agreement, 5 open courses over 200 rounds,
  start corner per id and (0,0) for an invalid id.

## Validation
- `cargo fmt --all --check`: ok
- `cargo test -p rustdoit-ship`: 5 passed
- `cargo clippy -p rustdoit-ship --all-targets -- -W clippy::pedantic -D warnings`: clean

## Questions and answers
None.
