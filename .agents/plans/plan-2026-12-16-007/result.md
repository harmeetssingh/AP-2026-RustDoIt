# Result: reason phrases and captain proposal selection

## Changes

### `ship/src/phrases.rs`

- Assigned a message shorter than 120 characters to every variant of the `Reason` enum.

### `ship/src/crew/captain.rs`

- Implemented the captain logic for each round:
  - Receives proposals and reorders them using the `order` method.
  - Finds the minimum cost among proposals directed toward an island.
  - Discards `Dig` proposals whenever an island proposal has a lower cost.
- Added unit tests.

## AI-generated parts

- Unit tests.

## Validation

- Reason phrases, captain logic, and unit tests are in place.