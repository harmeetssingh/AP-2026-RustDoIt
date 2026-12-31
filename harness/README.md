# rustdoit-harness

Plays one game of RustDoIt: our Chart with the group's Islands, the Admiralty,
the Ships bought at the fair (otherwise La Ciurma), then prints the outcome.
At the moment two bought Ships work (In Rust We Trust and Rustein), so four slots sail La Ciurma.

```sh
cargo run -p rustdoit-harness -- --seed 1
cargo run -p rustdoit-harness -- --seed 7 --record game.txt --verify-replay
```

## Options

| Option | Meaning | Default |
|---|---|---|
| `--seed <n>` | game seed, decimal or `0x` hex | `0x52757374446F4974` |
| `--mode <m>` | `sequential` or `simultaneous` | `simultaneous` |
| `--rounds <n>` | round cap | 200 |
| `--deadline <ms>` | round deadline per Ship | 500 |
| `--radius <n>` | archipelago radius | 12 |
| `--islands <n>` | number of Islands, hence of Clues | 8 |
| `--record <path>` | write the game record (it holds the seed) | none |
| `--verify-replay` | replay the record on a fresh Chart and compare | off |
| `--watch` | show the game in the Cartographer | off |
| `--help` | print the usage | |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | the game was played, or the help was printed |
| 1 | the world could not be generated; no Ship was started |
| 2 | invalid command line; nothing was played |
| 3 | the replay diverged from the game, or its world could not be regenerated |
| 4 | the record could not be written (the outcome is still printed) |

Logs are JSON on stderr, filtered by `RUST_LOG` (default `error`).

## Watching a game

`--watch` shows the game in the Cartographer. Type `help` on stdin for its
commands. The game does not wait for the viewer: if stdin closes or you type
`quit`, the game runs on without it. After the game ends, the binary waits up to
five seconds for the Cartographer to finish drawing.

## Layout

- `src/cli.rs`: command line parsing (no I/O).
- `src/fleet.rs`: the fleet (bought Ships, otherwise La Ciurma) and the `HoldShip` stub.
- `src/summary.rs`: the end-of-game text.
- `src/watch.rs`: the Cartographer for `--watch`.
- `src/lib.rs`: `run_game`, the replay check and `execute`.
- `tests/`: the command line, whole games (including hostile Ships), and the binary's output.
