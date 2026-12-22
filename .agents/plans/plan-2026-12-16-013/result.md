# Result

- `ship/src/crew/digger.rs`: doc comments rewritten (module, `Digger`, `propose`, `sprint`, `dig`).
  `propose` now says when the Digger proposes: one candidate, 2 to `dig_max`, otherwise nothing.
  No logic change.
- 6 tests added at the bottom, one per case of the plan. Candidates are set with `Beliefs::new`, so
  the walled cell (not admissible, as it touches land) can still be a candidate.
- Validation: not run yet. This session had no shell on the user's machine, so
  `cargo fmt --all`, `cargo test` and `cargo clippy --all-targets -- -W clippy::pedantic -D warnings`
  are still to be run there.
- Not committed, as asked.
