# Plan: rewrite islands to implement the shared `Island` trait

Scope: `islands/harmeetsingh-broker` and `islands/harmeetsingh-drydock`.

## Rules

- Follow the shared `islandtrait` interface from `common` without modifying the common crate.
- Keep each island's distinct behavior intact while updating signatures and return types.

## Steps

1. Import `islandtrait` from `common` in both island crates.
2. Rewrite `Broker` and `Drydock` to implement the shared `Island` trait.
3. Update/regenerate unit tests against the new trait interface.
4. Validate both crates with `cargo test` and write `result.md`.