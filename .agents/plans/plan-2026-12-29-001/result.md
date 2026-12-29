# Result

## Changes

- Added `chart/README.md`. No code changed, nothing committed.

## Validation

Done in a scratch copy of the crate, without `GroupRoster` and its 8 island dependencies:

- `cargo test -p rustdoit-chart`: 97 unit tests and the conformance test pass.
- Generation time (release, 5 seeds, default params except the radius): at most 0.10 s with
  radius 12; 5.0 to 20.4 s with radius 40.
- `CantPlace { item: Rock }` over 200 seeds (default params except radius and island count):

| Radius | 1 island | 2 islands | 3 islands | 4 islands |
|---|---|---|---|---|
| 7 | 200 | 71 | 7 | 0 |
| 8 | 200 | 46 | 6 | 2 |

Not tested: the full workspace, with `GroupRoster` and the island crates.

## Questions and answers

None.
