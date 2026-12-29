# Chart

The Chart owns the true state of a game: the map, the Treasure, the Islands and the six Ships.
It generates the Archipelago from a seed, checks and applies the Ships' actions, closes each
round, and gives each Ship its own view of the sea. It implements the Working Group's `Chart` trait.

## Main parts

### Generation (`src/generation.rs`, `src/generation/`)

`generate(seed, params)` always gives the same world for the same input. It:

1. refuses a radius that is not greater than the vision range;
2. splits the seed into a generation seed and a weather seed;
3. places the Islands and grows them, then the cliffs, then the rocks;
4. checks that the clear water is connected;
5. chooses the Treasure cell;
6. gives each Island a true Clue and checks that together they leave only the Treasure.

If the water is split, the Treasure has no cell, or the Clues are not enough, it tries the next
seed, up to 100 attempts. Any other error is returned at once.

### Rounds (`src/rules.rs`, `src/apply.rs`, `src/round.rs`)

- `validate` checks an action without changing the state.
- `apply` checks it again, then carries it out. A stale action is dropped with a warning.
- `advance_round` increments the round and gives each Island its turn, including repairs and
  history for moored Ships. It returns the round's reports.

The game ends when a Ship declares the right Treasure cell, when all Ships have sunk, or when the
round cap is passed.

### Group roster (`src/group_roster.rs`)

A `Roster` lists the Island implementations a game can place. `GroupRoster` has our 8:

| Member | Islands |
|---|---|
| @TommasoCattelan | `Granny`, `MotherInLaw` |
| @Majheaale | `Huss`, `Pu` |
| @lucarchive | `IslaDeMuerta`, `MesianoIsland` |
| @hs824393 | `Broker`, `Drydock` |

Use it with `Chart<GroupRoster>`; plain `Chart` uses `BasicRoster`, which only has a minimal
Island. Each Island's seed picks its implementation, so a game can repeat some and leave out others.

## Tests

From the repository root:

```sh
cargo test -p rustdoit-chart                      # everything
cargo test -p rustdoit-chart --lib generation     # generation only
cargo test -p rustdoit-chart --test conformance   # Working Group conformance suite
```

## Known issues

- **Generation is slow on big seas.** With radius 40 and the other params at their defaults, five
  seeds took between 5 and 20 seconds each in a release build. The default radius, 12, took at most 0.1 s.
- **Small seas with few Islands can fail with `CantPlace { item: Rock }`.** With radius 7 or 8 and the
  other params at their defaults, 1 Island failed on all 200 seeds tried, 2 Islands on about a third
  or a quarter of them, and 3 Islands on about 3%. This error is not retried with another seed.
