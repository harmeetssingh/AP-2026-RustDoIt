# Result: island trait, mooring error handling, and initial Island 1 implementation

## Changes

### `islands/rustdoit-harmeetsingh-island1`

- Added `MoorRejection` error type to handle rejected ship mooring attempts.
- Added a history struct/record to track every ship that visits the island along with its interaction details.
- Defined the `Island` trait with the following methods:
  - `name`: returns the island name.
  - `max_berths`: returns the maximum number of mooring berths.
  - `can_moor`: checks whether a ship can moor.
  - `on_moor`: moors the ship or returns an error.
  - `on_leave`: handles a ship leaving the berth.
  - `remaining_wait`: returns the rounds remaining before providing a clue.
- Started the `Isola1` implementation (`impl Island for Isola1`).

## AI-generated parts

- Brainstorming an initial concept/idea for the island.
- Fixing compilation errors.

## Validation

- Initial trait and `Isola1` implementation in place; ready to finish the island logic and add tests.