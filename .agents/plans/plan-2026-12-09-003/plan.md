# Plan: complete Island 1, start Island 2, and add tests

Scope: Island 1 and Island 2 crates.

## Rules

- Reuse Island 1's structure as the base for Island 2 and adjust only the behavior specific to Island 2's design.
- KISS: finish `ask_clue` and tests for Island 1 before adapting the code for Island 2.

## Steps

1. Finish Island 1 by implementing `ask_clue` to handle how the island responds to ships requesting a clue.
2. Add unit tests for Island 1.
3. Duplicate Island 1's code as the starting point for Island 2 and update its functions to match Island 2's concept.
4. Add unit tests for Island 2.
5. Validate both islands with `cargo test` and write `result.md`.