# Plan: review of the Admiralty against the Protocol

## Goal
Review `lib.rs`, `engine.rs`, `transport.rs`, `protocol.rs`, `record.rs` and
`conflict_order.rs` (the version on the WG Common Code `main`, rev `db59aa3`)
against `protocol.tex`. Find bugs, inconsistencies and non-conformities, fix
them, comment the code where needed, and keep every check green.

## Steps
1. Build a workspace with the Common Code at `db59aa3` and the uploaded sources;
   run fmt, build, clippy pedantic and the 88 tests as a baseline.
2. Read the Protocol section by section and check every rule that concerns the
   Admiralty: shape, Welcome, rounds and order of business, modes, conflicts,
   the Chart interface, mail, Cartographer, errors and hostile input, logging,
   WG choices (channels, conflict order, deadlines, channel capacity), views.
3. Read the WG crates the Admiralty depends on (`messages`, `views`, `shared`,
   `logging`) to check types and behaviour, not just names.
4. Fix what is wrong, smallest change first; add a regression test for every
   behaviour fix and check that it fails on the original code.
5. Document every public item and every panic (AGENTS.md); explain the
   non-obvious code in comments.
6. Write the review report (`REVISIONE.md`) with file/line, severity, Protocol
   section and fix, plus the Protocol defects to send to the WG.

## Validation
`cargo fmt --all --check`, `cargo build -p admiralty`,
`cargo clippy -p admiralty --all-targets -- -W clippy::pedantic -D warnings`,
`cargo test -p admiralty` (5 runs in a row).
