# La Ciurma

**The RustDoIt ship for the Archipelago** · UniTN Advanced Programming 2026/27

La Ciurma ("the crew") is a treasure hunter. It tours the islands for clues, rules out every cell the treasure cannot be in, and sails to the last one to declare it.
It makes no alliances, it trusts no letters, and it never sends an action the referee would reject.

On our test bench it wins **30 games out of 30**, in **45 rounds on average**, without a single
rejected action or late answer.

---

## Why pick La Ciurma

- **It never needs anyone.** It plays and wins even if every other ship ignores it or lies to it for
  200 rounds — the two tests the course requires of every ship.
- **It never wastes your rounds.** Every action goes through a guard that applies the same rules as
  the Chart: no moves against the wind, onto land or rocks, into occupied cells, no shots out of range.
- **It never crashes.** Unexpected, duplicated or out-of-order messages are handled, not panicked on.
- **It is deterministic.** Same game, same moves: any problem you report, we can replay exactly.
- **It explains itself.** One log line per round says what it did and why.

## Quick start

Add the ship to your `Cargo.toml`:

```toml
[dependencies]
rustdoit-ship = { git = "https://github.com/lucarchive/AP-2026-RustDoIt", tag = "<fair tag>" }
```

It is built against the Common Code at rev `275f3b6`; use the same rev in your workspace, or tell us
which one you are on.

Run it like any other `ShipTrait` ship, in its own thread:

```rust
use common::shiptrait::ship_trait::ShipTrait;
use rustdoit_ship::RustDoItShip;

let handle = std::thread::spawn(move || RustDoItShip::new(channels).run());
```

`run` returns on `GameOver`, or as soon as the Admiralty closes the channels.

## How it plays

Every round, a small crew looks at the situation and each member proposes what it would do. A captain
lines the proposals up by priority, the guard drops anything illegal, and the first one left is sent.

| Priority | What | When |
|---|---|---|
| 1 | **Declare** | We stand on the only cell the treasure can be in. |
| 2 | **Mooring defence** | We are hit while moored and staying is not worth the hull. |
| 3 | **Escape** | We are hit at sea: move away from the shooter, never against the wind. |
| 4 | **Sprint** | One candidate cell left: sail straight to it. |
| 5 | **Dig** | Two or three cells left: try them in the order that finds the treasure soonest. |
| 6 | **Work at the island** | Moor, ask for the clue, wait it out, confirm it is full strength. |
| 7 | **Island tour** | Sail to the island that costs the fewest rounds, wind included. |
| 8 | **Hold** | Always valid, always last. |

A few choices that make the difference:

- **Wind-aware routes.** The wind is predictable, so routes are planned round by round; sometimes
  waiting one round for the wind to turn beats the long way round.
- **Honest costs.** An island costs the voyage, plus mooring and asking, plus the wait we expect there,
  learned from what the islands actually did.
- **Patience with a limit.** Casting off resets an island's wait, so the ship leaves only when another
  island is clearly cheaper.
- **Watered-down clues are caught.** After the first clue the ship asks once more to learn whether it
  holds the full-strength version; if the treasure is still uncertain, it goes back until it does.
- **It reacts to shots, not to shadows.** A rival nearby is not a threat; a rival that fires is.
- **It clears the road.** A visible ship in range that blocks the next cells of the route gets shot.
- **It believes islands, not ships.** Island clues are always true and narrow the search; letters can
  lie, so they never do.

## Tuning

All the strategic numbers live in one place, `ship/src/tuning.rs`:

| Setting | Default | Meaning |
|---|---|---|
| `budget_percent` | 80 | Share of the round's deadline the ship uses to think. |
| `dig_max` | 3 | Start digging when this many candidate cells or fewer are left. |
| `horizon_extra` | 8 | Extra rounds the routes look ahead. |
| `confirm_wait_max` | 3 | With a clue in hand, waits longer than this make leaving worth considering. |
| `pause_after_refusal` | 15 | Rounds before going back to an island that refused us. |
| `mooring_pause` | 3 | Rounds before retrying a mooring that was denied. |
| `alert_extra` | 1 | Cells beyond cannon range that still count as a threat. |
| `rocks_forbidden` | true | Never sail onto rocks. |

## Logs

The ship logs through the Common Code `logging` crate on the target `ship::<id>`:

- `info` — one line per round: the action, why, and how many candidate cells are left;
- `warn` — anything the referee rejected or the guard discarded;
- `trace` — messages and events in detail.

It never logs the game seed or the round token.

## Tested

- **Unit tests** for every part of the ship: map and routes, clues, state, lookout, navigator, digger,
  captain, guard.
- **Contract tests** (`tests/contract.rs`): the ship answers every round once, with the right round and
  token, on time, and shuts down cleanly.
- **Test bench** (`tests/bench/`): a fake Admiralty and Chart that play full games against the ship —
  lying ships, refusing islands, weakened clues, rivals parked on the treasure, short deadlines.
- **Required tests** (`tests/mandatory.rs`): nobody ever answers, and 200 rounds of invented clues.

```bash
cargo test -p rustdoit-ship
```

## Support

Found a bug, or have a question before the fair? Open an issue with the **Ship support** form:
<https://github.com/lucarchive/AP-2026-RustDoIt/issues/new/choose>.

To let us reproduce the game, include as much of this as you can:

- the game seed and the `Params` (or say they are the defaults);
- the other ships in the game, with their crate and version or rev;
- the Admiralty and Chart you used, and the turn mode;
- the round where it went wrong and what you expected instead;
- the ship's log (`ship::<id>` target), at least around that round.

The ship is deterministic: with the same seed, the same parameters and the same opponents it makes
the same moves, so with these details we can replay the game exactly.

Other contact: Telegram's WGL.

## The crew behind the crew

| | |
|---|---|
| **Luca** | Brain, Bridge, stopwatch, Navigator (islands, defence, escape), tuning, contract tests |
| **Tommaso** | Sea map, clues and candidate cells, ship state, Lookout, wind-aware routes, Digger |
| **Gill** | Guard, Logbook, test bench, required tests |
| **Harmeet** | Digging order, Captain, the Logbook's pirate phrases |