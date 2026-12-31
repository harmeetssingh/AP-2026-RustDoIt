# Broker

Broker sells its Clue in two stages and trades mooring history about rival ships.

- **Two-stage Clue:** the first visit costs `2` rounds and returns a weakened Clue (or the full Clue immediately if it cannot be safely weakened, such as a `Nearer` clue that no longer holds the real cell). The second visit costs `5` rounds for the full-strength Clue.
- **Penalty for leaving early:** departing before the required wait adds `+2` rounds to future waits, up to 2 times (`+4` max).
- **Rival history:** offers the optional `ask_history` service, returning the mooring rounds of all other ships that have visited.
- **Two berths:** up to 2 ships can moor simultaneously. Ships that already have the full Clue are refused.

## Tests

```sh
cargo test -p rustdoit-harmeetsingh-broker