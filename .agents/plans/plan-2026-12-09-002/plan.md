# Plan: split `chart/src/generation.rs` into submodules

Pure move: no logic, name, comment or test changes. `lib.rs` and `wg.rs` untouched.

1. Cut each item out of `generation.rs` by line range (script, so the text is copied exactly) into:
   - `generation/islands.rs`: `place_islands`, `grow_islands`, `is_free`, `can_grow_into`, `room_for_cliffs`, `free_around`
   - `generation/hazards.rs`: `place_cliffs`, `place_rocks`
   - `generation/water.rs`: `water_connected`, `could_split_water`
   - `generation/treasure.rs`: `place_treasure`, `next_to_cliff`
   - `generation/clues.rs`: `within_clue`, `beyond_clue`, `half_plane_clues`, `nearer_clue`, `make_clues`,
     `candidate_clues`, `best_clue`, `is_solvable`
2. Moved fns: `fn` → `pub(super) fn`. Each new file: one `//!` line + only the imports it needs
   (cross-module calls via `super::<module>::<fn>`).
3. `generation.rs`: keeps `World`, `IslandSpec`, `MAX_ATTEMPTS`, `generate`, `generate_attempt`,
   `build_world`, `generate_seeds`, `forbidden_cells`; declares the 5 modules and imports the fns it calls.
4. `tests.rs`: only add `use super::<module>::{..}` lines for the moved fns the tests call.
5. Validate: `cargo fmt --all --check`, `cargo clippy -p rustdoit-chart --all-targets`,
   `cargo test -p rustdoit-chart` (57 tests must still pass); check that the moved bodies are identical
   by comparing the sorted lines of the old file with the new files.
6. Write `result.md`.
