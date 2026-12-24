# Result: Huss and PU at the README path (#52, #51)

## Changes

| Before | After |
|---|---|
| `islands/gill-islands/src/huss.rs` | `islands/Majheaale-huss/src/lib.rs` (package `rustdoit-majheaale-huss`) |
| `islands/gill-islands/src/pu.rs` | `islands/Majheaale-pu/src/lib.rs` (package `rustdoit-majheaale-pu`) |
| `islands/gill-islands/tests/huss.rs` | `islands/Majheaale-huss/tests/huss.rs` |
| `islands/gill-islands/tests/pu.rs`, `pu_scenarios.rs` | `islands/Majheaale-pu/tests/` |

- The rules of the two islands did not change. In the code only one doc link of Huss
  (`crate::pu`, now in another crate) became plain text.
- `chart/Cargo.toml`, `chart/src/group_roster.rs`, `ship/Cargo.toml` and
  `ship/tests/real_islands.rs`: only the lines that named the old crate.
  The order of the roster is the same, so the same seed gives the same game.
- The `TODO(#52)` in `chart/Cargo.toml` stays: the other members' islands are not done here.

## Validation

- `cargo fmt --all --check`: ok.
- `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings`: ok.
- `cargo doc` of the two crates with `-D warnings`: ok.
- All the tests of the workspace: 583 passed before, the same 583 after.

## Left to others

- `.github/CODEOWNERS` (@lucarchive): the line `/islands/gill-islands/` is now unused and can go.
  `/islands/Majheaale-*/` already covers the new folders.

## Questions and answers

- Which islands? "fai solo le mie": only Huss and PU.
