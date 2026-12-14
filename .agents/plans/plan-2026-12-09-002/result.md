# Result: split `chart/src/generation.rs` into submodules

## Changes

| File | Content | Lines |
|---|---|---|
| `chart/src/generation.rs` | `World`, `IslandSpec`, `MAX_ATTEMPTS`, `generate`, `generate_attempt`, `build_world`, `generate_seeds`, `forbidden_cells`; declares the 5 modules | 260 |
| `chart/src/generation/islands.rs` | `place_islands`, `grow_islands`, `is_free`, `can_grow_into`, `room_for_cliffs`, `free_around` | 239 |
| `chart/src/generation/hazards.rs` | `place_cliffs`, `place_rocks` | 121 |
| `chart/src/generation/water.rs` | `water_connected`, `could_split_water` | 67 |
| `chart/src/generation/treasure.rs` | `place_treasure`, `next_to_cliff` | 51 |
| `chart/src/generation/clues.rs` | `within_clue`, `beyond_clue`, `half_plane_clues`, `nearer_clue`, `make_clues`, `candidate_clues`, `best_clue`, `is_solvable` | 208 |

- Moved fns changed from `fn` to `pub(super) fn`. Nothing else in them changed.
- Each new file has a one-line `//!` and only the imports it needs; cross-module calls use
  `super::islands::is_free` and `super::water::{could_split_water, water_connected}`.
- `generation.rs` keeps its header and comments. Its imports were cut down to what it still uses,
  and it now imports the moved fns it calls.
- `tests.rs`: only 5 `use super::<module>::{..}` lines added; no test changed.
- `lib.rs` and `wg.rs` were not touched.

## Validation

- Moved text compared against the original file (sorted lines, without imports and `//!`): identical, except that
  `cargo fmt` wrapped the `can_grow_into` signature onto several lines because `pub(super) ` pushed it past 120 columns.
- `cargo fmt --all --check`: passes.
- `cargo clippy -p rustdoit-chart --all-targets`: no warnings for the crate (the only warnings are the
  existing unused workspace dependency warnings from the root `Cargo.toml`).
- `cargo test -p rustdoit-chart`: 57 passed, 0 failed (same as before).

## Questions and answers

- None asked. Nothing was committed.
