# Plan: island trait, mooring error handling, and initial Island 1 implementation

Scope: `islands/rustdoit-harmeetsingh-island1`.

## Rules

- Keep the trait interface clean and strictly focused on mooring, departures, and clue waiting logic.
- KISS: complete the core contract and data structures before adding complex edge cases or extra services.

## Steps

1. Define the return type for rejected moorings (`MoorRejection`) and plan how the island responds to clue requests.
2. Define the `Island` trait covering identity, berth capacity, mooring lifecycle, and remaining wait rounds.
3. Add a history struct/record to track each ship's visits and interactions with the island.
4. Start implementing `Isola1` with `impl Island for Isola1`.
5. Validate compilation and write `result.md`.