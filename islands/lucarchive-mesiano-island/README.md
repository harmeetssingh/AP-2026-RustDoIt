# Mesiano Island

A quick stop: it gives a strong Clue fast, but only one Ship can moor at a time and the repair is minimal.

- **One berth:** only one Ship can be moored here. A Ship that is already moored cannot moor again.
- **The first Clue:** ask after 3 rounds of waiting and you get a weakened Clue. If that Clue cannot be
  weakened, you get the full Clue at this first answer.
- **The full Clue:** after the weakened Clue, wait 3 more rounds and ask again. Then this island has
  nothing more to give you.
- **Leaving early:** the wait is kept. Rounds spent away do not count, and the wait goes on from where
  it stopped when you come back.
- **The hull:** 1 point of repair, once per Ship for the whole game. Later visits give no repair.
- **History:** a moored Ship can ask for the visit rounds of the other Ships. Its own visits are not
  listed.

## At a glance

| Berths | First Clue | Full Clue | Repair | Leaving early |
|--------|------------|-----------|--------|---------------|
| 1 | after 3 rounds, weakened | 3 more rounds after the first | 1 point, once per Ship | Wait is kept; time away does not count |

## Playing against it

- The whole Clue costs 6 rounds (3 + 3). Leaving between the two keeps your progress, so a short stop is not wasted.
- While you sit in the only berth, no other Ship can moor here.
- The repair works only on your first visit. After that, this island does not help your hull.

## Tests

```sh
cargo test -p rustodit-lucarchive-island1
```

The tests cover the single berth, the 3-round waits, the weakened and full Clues, the "nothing more"
state, the one-time repair, leaving and returning, and the rivals' history.
