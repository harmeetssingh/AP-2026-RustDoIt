# Result: initial setup and command parsing for the Cartographer

## Changes

### `cartographer`

- Imported the required types and protocols from `common`.
- Added the enum representing events that can occur during a match.
- Added the enums for user commands (`UserCommand`) and command parsing errors (`UserCommandError`).
- Added `parse_user_command` to convert raw text input into structured commands.

## AI-generated parts

- `parse_user_command` function.

## Validation

- Initial command parsing and data structures are in place; ready for the spectator loop, rendering, and unit tests.