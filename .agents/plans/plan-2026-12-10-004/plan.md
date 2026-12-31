# Plan: initial setup and command parsing for the Cartographer

Scope: `cartographer` crate.

## Rules

- Reuse shared types and message protocols from the common code crate.
- KISS: start with the event/command data model and text parsing before implementing the full observer loop and rendering.

## Steps

1. Import the required geometry, message, shared, and view types from `common`.
2. Define the types for the privileged spectator (events and user commands/errors).
3. Implement `parse_user_command` to convert raw text input into structured commands.
4. Write `result.md`.