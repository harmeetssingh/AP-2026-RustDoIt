# Result: fix `clippy::assert_is_empty` errors in the chart tests

## Changes

- `chart/src/tests/scenarios.rs`
  - Lines 170, 243, 709: `assert!(find(..).is_empty())` → `assert_eq!(find(..), Vec::<&Report>::new())`.
  - Line 366: `assert!(chart.advance_round().is_empty())` → `assert_eq!(chart.advance_round(), Vec::<Report>::new())`.
  - Added `Report` to the `use common::views::{..}` import.
  - `cargo fmt` wrapped the three `find(..)` assertions onto several lines.
- No test logic changed: an empty `Vec` compares equal only to an empty `Vec`; on failure the
  offending reports are now printed.
- Not changed: `assert!(chart.ships[_].clues.is_empty())` (lines ~544, ~797) — CI did not flag them.
- Not changed: the manifest warnings (unused workspace deps `crossbeam-channel`, `logging`; unused
  `common` in `ship` and `harness`). They are warnings, do not fail CI, and are outside the chart crate.

## Validation

- All edited lines were authored by the current git user (`git blame` → 026ed96, lucarchive).
- `cargo fmt --all --check`: passes.
- `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`: passes locally.
  Note: local clippy is 0.1.89, which predates the `assert_is_empty` lint (CI uses 1.100), so the
  lint itself could not be run locally; every flagged line was fixed according to the lint's help text.
- `cargo test -p rustdoit-chart`: 97 + 1 passed, 0 failed.

## Questions and answers

None.
