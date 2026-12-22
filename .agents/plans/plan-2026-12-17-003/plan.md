# Plan: fix `clippy::assert_is_empty` errors in the chart tests

CI (clippy 1.100, `-W clippy::pedantic -D warnings`, and `#![deny(clippy::pedantic)]` in `chart/src/lib.rs`)
fails on 4 `assert!(x.is_empty())` calls in `chart/src/tests/scenarios.rs` (lines 170, 243, 366, 709).
All 4 lines were written by the current git user (`git blame`: commit 026ed96, lucarchive).

## Steps

1. Replace each `assert!(x.is_empty())` with `assert_eq!(x, Vec::<T>::new())`, where `T` is `&Report`
   for `find(..)` (returns `Vec<&Report>`) and `Report` for `advance_round()` (returns `Vec<Report>`).
   This is what the lint asks for (the value is shown on failure), and is more readable than the
   `[] as [T; 0]` suggestion.
2. Import `Report` from `common::views` in `scenarios.rs`.
3. Leave the manifest warnings alone: they are warnings, not errors, are outside the chart crate,
   and the `ship`/`harness` manifests may belong to other users.
4. Validate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`,
   `cargo test -p rustdoit-chart`. Local clippy is 1.89, which does not have `assert_is_empty`; check with
   grep that no `assert!(… .is_empty())` remains in the chart crate.
5. Commit: `test(chart): use assert_eq! for emptiness checks`.
