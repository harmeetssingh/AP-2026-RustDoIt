# Plan: rewrite the Cartographer to use the common code types

Scope: `cartographer` crate.

## Rules

- Reuse the shared types, protocols, and message definitions from `common` without duplicating them locally.
- Remove temporary local protocol definitions once replaced by `common`.

## Steps

1. Remove the temporary `protocol` module.
2. Rewrite all Cartographer methods to use the shared types from `common`.
3. Update/regenerate unit tests against the new `common`-based implementation.
4. Validate with `cargo test -p cartographer --lib` and write `result.md`.