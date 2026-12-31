# Plan: digging module for treasure declaration routing

Scope: `ship/src/compute/digging.rs`.

## Rules

- Keep the module focused solely on selecting and ordering `Declare` actions across candidate cells.
- KISS: minimize the number of rounds needed to visit candidates and find the treasure without coupling this logic to unrelated ship modules.

## Steps

1. Create `ship/src/compute/digging.rs`.
2. Implement the logic that manages how `Declare` actions are performed across the candidate treasure locations to minimize total rounds.
3. Validate with `cargo test` and write `result.md`.