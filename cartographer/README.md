# Cartographer

Interactive observer and controller for a running game, connected to the Admiralty via a WG channel.

- **Map & fleet view:** renders an ASCII hex grid (omitted for maps with radius > 25) and a live fleet summary showing each ship's status, position, hull, mooring state, ally, and clues count.
- **Game control:** send `pause`, `resume`, `step`, `dump`, `mode <seq|sim>`, `deadline <ms>`, or `expire <ship_id>` to the Admiralty while the match is running.
- **Inspection:** use `ship <ship_id>` or `island <island_id>` to inspect a ship's details or an island's footprint and moored ships from the latest snapshot.
- **Safe disconnect:** typing `quit` (`exit`, `q`) or closing stdin detaches the observer while letting the match continue.

## Commands

| Command | Alias | Action |
|---|---|---|
| `pause` | `p` | Pause the match |
| `resume` | `r` | Resume the match |
| `step` | `s` | Advance one round while paused |
| `dump` | `d` | Request the current state snapshot |
| `redraw` | `view` | Re-render the latest snapshot |
| `mode <seq\|sim>` | — | Switch turn mode (`sequential` / `simultaneous`) |
| `deadline <ms>` | — | Set the round deadline in milliseconds (`u32`) |
| `expire <ship_id>` | — | Force-expire the turn for a ship (`u8`) |
| `ship <ship_id>` | — | Inspect a ship's status, visible ships, and clues |
| `island <island_id>` | — | Inspect an island's cell footprint and moored ships |
| `help` | `h`, `?` | List available commands |
| `quit` | `exit`, `q` | Exit the Cartographer without stopping the game |

## Tests

```sh
cargo test -p cartographer --lib