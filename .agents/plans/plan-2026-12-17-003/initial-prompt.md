In the current repo look for the chart and fix the errors given by clippy. Follow the directives in agents.md. This is what github gives as an error: cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings

(GitHub Actions log, abridged to the errors:)

error: used `assert!` to check that a value is empty
   --> chart/src/tests/scenarios.rs:170:5
170 |     assert!(find(&reports, |e| matches!(e, Event::Inherited { .. })).is_empty());
    = note: `#[deny(clippy::assert_is_empty)]` implied by `#[deny(clippy::pedantic)]`
help: use `assert_eq!` to show the value on failure

error: used `assert!` to check that a value is empty
   --> chart/src/tests/scenarios.rs:243:5
243 |     assert!(find(&reports, |e| matches!(e, Event::Missed { .. })).is_empty());

error: used `assert!` to check that a value is empty
   --> chart/src/tests/scenarios.rs:366:5
366 |     assert!(chart.advance_round().is_empty());

error: used `assert!` to check that a value is empty
   --> chart/src/tests/scenarios.rs:709:5
709 |     assert!(find(&reports, |e| matches!(e, Event::AllianceBroken { .. })).is_empty());

error: could not compile `rustdoit-chart` (lib test) due to 4 previous errors

(Also present, as warnings only: unused workspace dependencies `crossbeam-channel` and `logging` in Cargo.toml,
unused dependency `common` in harness/Cargo.toml and ship/Cargo.toml.)
