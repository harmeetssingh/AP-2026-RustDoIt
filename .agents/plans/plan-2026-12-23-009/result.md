# Result: rewrite the Cartographer to use the common code types

## Changes

### `cartographer`

- Removed the temporary `protocol` module.
- Rewrote all methods to use the shared types and messages from `common`.
- Added/updated unit tests covering the rewritten implementation.

## AI-generated parts

- Unit test generation.

## Validation

- Cartographer now uses `common` types directly and has unit tests in place.