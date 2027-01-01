# Plan

1. `ship/src/crew/gunner.rs`, comments only: add a doc comment on `propose` that lists when it
   shoots, and make the other comments clearer. The code does not change.
2. Add `mod tests` at the bottom, with `cell`, `map` and `memory` from `test_utils`: radius 4, one
   island at the centre, our ship moored next to it with a pending wait. One test for each case:
   - shoots a still rival with hull <= `bombard_damage`
   - no shot if the hull is unknown or too high
   - no shot the first time we see the rival
   - no shot if we are not waiting
   - no shot if the rival is out of range
   - more targets: lowest hull, then lowest id
   `propose` is called twice where the gunner needs the cells of the last round.
3. Run `cargo fmt --all`, the ship tests and clippy pedantic with `-D warnings`.
4. Write `result.md`. No commit.
