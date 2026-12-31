# Plan: initial setup and core geometry/clue types for island 1

Scope: `Cargo.toml` (workspace members) and `islands/rustdoit-harmeetsingh-island1`.

## Rules

- Keep the initial data model minimal and focused on core map geometry and clue handling.
- KISS: define only the required types and methods before implementing the full island logic.

## Steps

1. Register `"islands/rustdoit-harmeetsingh-island1"` in the root `Cargo.toml` workspace members.
2. Create the core types in `islands/rustdoit-harmeetsingh-island1`:
   - `struct Cell`: represents a map cell using 3 coordinates, with:
     - `new(a1, a2, a3)` to create a new cell.
     - `neighbors(self)` returning the 6 adjacent cells as an array (top-right, right, bottom-right, bottom-left, left, top-left).
     - `distance(self, other)` to compute the distance between two cells for clue evaluation.
   - `enum Axis`: represents the map axes.
   - `enum Clue`: represents the island clue, with:
     - `holds(self, cell)` to check whether a cell satisfies the clue.
     - `weaken(self, step, sea_cells)` to weaken the clue.
3. Validate with `cargo test` once the crate compiles.
4. Write `result.md`.