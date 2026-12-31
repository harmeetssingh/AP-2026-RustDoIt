# Drydock

Drydock hands out its full-strength Clue directly and repairs hulls while ships wait.

- **Full Clue only:** never weakens the Clue. A moored ship waits `4` rounds for the original, full-strength Clue.
- **Penalty for leaving early:** departing before the required wait adds `+3` rounds to future waits, up to 2 times (`+6` max).
- **Hull repair:** offers the optional `repair_hull` service (`+1` HP), available once every `2` rounds per ship.
- **Single berth:** only 1 ship can moor at a time. Ships that already have the full Clue are refused.

## Tests

```sh
cargo test -p rustdoit-harmeetsingh-drydock