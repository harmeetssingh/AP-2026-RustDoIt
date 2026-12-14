# Result: review of the Admiralty against the Protocol

## Changes
- `transport.rs`: the collect loop checks the deadline itself (crossbeam's
  `select_deadline` returns a ready operation even after the deadline, so a
  Ship flooding wrong-round submissions kept the round open for ever); the
  drain before a round and the sweep at the deadline read at most what is
  queued (`drain`, `sweep`); `Event` renamed `Ready`; module title.
- `protocol.rs`: `Chart::is_sunken` and `Chart::learn` from the Protocol, with
  default bodies; `ShipStatus` re-exported; the four deliberate differences from
  the Protocol's `Chart` written down; every method documented.
- `engine.rs`: one `in_game` test based on `is_sunken` (a Chart may return a
  `ShipStatus::Sunk` view); `learn` called for every delivered letter with
  clues (`relay`); the game summary is written when the game ends; a warning
  when the cap is reached without an outcome; `Dump` leaves out letters that
  will be dropped; comments on every private item; module title.
- `record.rs`: `deliverable`, shared with the engine; `replay` repeats `learn`.
- `lib.rs`: crate title; the `[transport]: threads;` line, parsed as a markdown
  link definition, rewritten (clippy `doc_nested_refdefs`).
- `conflict_order.rs`: docs only.
- Every file formatted (`cargo fmt`), with a final newline.
- Tests: `tests/review.rs` (3 regression tests), `tests/fake/mod.rs`
  (`sunk_view`, `learned`), `tests/logs.rs` (summary before the engine is dropped).

## Validation
- Baseline on the uploaded files: `cargo fmt --check` failed, `clippy` failed
  (`doc_nested_refdefs` in `lib.rs`), 88 tests passed.
- After: `cargo fmt --all --check` ok, `cargo build -p admiralty` ok,
  `cargo clippy -p admiralty --all-targets -- -W clippy::pedantic -D warnings` ok,
  `cargo doc -p admiralty --no-deps` without warnings, `cargo test -p admiralty`:
  91 passed (88 + 3), 5 runs in a row.
- The flood test fails on the original `transport.rs` (three 50 ms rounds took
  5.0 s, i.e. until the flood stopped); the sunk-view test fails on the original
  engine (no `GameOver` for the sunk Ship).

## Questions and answers
- Q: Check the Admiralty code for errors, inconsistencies, bugs and conformity
  with the Protocol, comment the code where needed.
  A: Done with the help of Claude (AI assistant); findings in `REVISIONE.md`.
- Q (open, for the WG): what must the Chart do with `learn`? We call it for every
  delivered letter carrying clues; the default does nothing.
