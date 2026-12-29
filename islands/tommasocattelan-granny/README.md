# Granny

Granny tells you her Clue, but only at the end of a long story.

- **The long story:** a ship waits `round_cap / 20` rounds (at least 1) for the full Clue. With the
  default 200 rounds, that is 10.
- **The vague hint:** ask before the end and you get a weakened Clue, which gets better the longer
  you listen. If she has no useful hint this round, she tells you to wait one more.
- **She remembers:** leave early and the story goes on from where she stopped when you come back.
- **She fixes the hull:** 1 point while you are moored, at most once per story length for each ship.
- **Everyone can moor:** she has 6 berths, one for each ship.

## Tests

```sh
cargo test -p rustdoit-tommasocattelan-granny
```
