# Plan: reason phrases and captain proposal selection

Scope: `ship/src/phrases.rs` and `ship/src/crew/captain.rs`.

## Rules

- Keep every message mapped to `Reason` concise (under 120 characters).
- KISS: keep proposal ordering and selection simple and localized inside `captain.rs`.

## Steps

1. In `ship/src/phrases.rs`, map every variant of the `Reason` enum to a message of less than 120 characters.
2. In `ship/src/crew/captain.rs`, implement the captain logic to receive round proposals, reorder them via `order`, and discard `Dig` proposals when an island proposal has a lower cost.
3. Add unit tests for the new behavior.
4. Write `result.md`.