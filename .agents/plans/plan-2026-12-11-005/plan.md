# Plan: complete the Cartographer

Scope: `cartographer` crate.

## Rules

- Keep the spectator loop clean and decoupled from the Admiralty game logic (voluntary disconnect must not stop the match).
- KISS: focus on receiving state snapshots, rendering the map, handling user commands, and verifying behavior with unit tests.

## Steps

1. Add the enum/message handling to receive the match state from the Admiralty.
2. Implement the map and fleet rendering functions to display ships and terrain.
3. Complete the privileged spectator (`Cartographer`) loop, command handling, and stdin reader thread.
4. Add unit tests for the Cartographer.
5. Validate with `cargo test -p cartographer --lib` and write `result.md`.