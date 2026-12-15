# Result: review of PU and Huss

## Findings
- **Bug (PU), fixed.** `protocol.tex` ("What the Admiralty may rely on") says that
  at its turn an Island offers its services to every moored Ship, every round;
  the WG trait says right after `moor`. With a Chart that follows the Protocol,
  PU repaired a faithful Ship every round it stayed moored, against its own rule
  ("at every mooring"). Now one repair per visit (`repaired_this_visit`).
- **Doc (Huss), fixed.** The repair rule said "collected at the next mooring";
  with a Protocol Chart it is collected while still moored. Behaviour was already
  right (one repair per dossier); the doc now says so.
- No other defect found: waits fixed once announced and lowered only by
  `round_advance` of moored Ships; leaving resets the wait (Protocol and WG
  46f6732 `leave_berth`); `can_moor`, `is_moored`, `remaining_wait`,
  `has_more_to_offer` read-only; weakened Clues keep the variant and contain the
  original on the whole map; the original always arrives; history truthful,
  ascending, without the requester; deterministic (`BTreeMap`/`BTreeSet`, seed
  only); no panic path (all arithmetic saturating or bounded).
- Design notes (no change): Huss has one berth, so a Ship that never leaves keeps
  the others out (the trait gives no way to send it away); the crate doc of
  `lib.rs` lost its summary line (allowed, but rustdoc shows no summary).

## Changes
- `src/pu.rs`: once-per-visit repair; doc; comments on `can_moor`, `ask_clue`,
  `remaining_wait`, `repair_hull`, `ask_history`.
- `src/huss.rs`: doc of the repair rule; comments on `can_moor`, `ask_clue`,
  `remaining_wait`, `ask_history`.
- `tests/pu_scenarios.rs`: model knows the once-per-visit rule; new test
  `one_repair_per_visit_even_if_the_chart_asks_every_round`.
- `tests/huss.rs`: new test `a_chart_that_offers_repairs_every_round_gets_one_per_dossier`.

## Validation
- `cargo fmt --all --check`, clippy pedantic `-D warnings`, `cargo doc -D warnings`: ok
- `cargo test -p rustdoit-gill-islands`: 140 passed (64 Huss + 14 + 62 PU), 3 runs.

## Questions and answers
- Q: Full review, logic, bugs, protocol conformance, comments where needed.
  A: See findings above.
