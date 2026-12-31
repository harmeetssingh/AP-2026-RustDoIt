# Plan: add command-parsing tests, write READMEs, and standardize `.agents/plans`

Scope: `cartographer/src/tests.rs`, `cartographer/README.md`, `islands/harmeetsingh-broker/README.md`, `islands/harmeetsingh-drydock/README.md`, and my `.agents/plans` entries.

## Rules

- Keep changes minimal and strictly focused on tests and documentation (no logic changes).
- Match the repository's existing README style (following `Granny`) and `.agents/plans` format (`plan.md` / `result.md`).

## Steps

1. Add 2 unit tests in `cartographer/src/tests.rs` to verify `parse_user_command` on valid and invalid inputs.
2. Add `README.md` files for `cartographer`, `Broker`, and `Drydock`.
3. Rewrite my `.agents/plans` files (`plan.md` and `result.md`) to follow the repository structure.
4. Validate the new tests with `cargo test -p cartographer --lib parse_user_command` and write `result.md`.