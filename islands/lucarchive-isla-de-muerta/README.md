# Isla de Muerta

A harbour to camp on: it repairs every moored Ship each round, but it sells its Clue slowly.

- **Six berths:** every Ship can be moored here at the same time. A Ship that is already moored cannot moor again.
- **The first Clue:** after 4 rounds you get a weakened Clue. The weakening is 2 to 4 steps, picked from the
  game seed, so all Ships get the same one. If the Clue cannot be weakened that much, a smaller weakening is used.
- **The full Clue:** 8 more rounds after the weakened Clue. Then this island has nothing more to give you.
- **Leaving resets the wait:** leave before a wait ends and it starts again from zero when you return.
  A weakened Clue you already have is kept, but the full Clue still costs 8 rounds.
- **The hull:** 1 point of repair every round while you are moored. The Chart caps it at full hull.
- **History:** a moored Ship can ask for the visit rounds of the other Ships. Its own visits are not listed.

## At a glance

| Berths | First Clue | Full Clue | Repair | Leaving early |
|--------|------------|-----------|--------|---------------|
| 6 | after 4 rounds, weakened by 2 to 4 | 8 more rounds after the first | 1 point every round | Wait starts again from zero |

## Playing against it

- Camping heals 1 point a round, so a Ship that stays can hold its hull against a single attacker.
- With the default parameters, a bombard does 1 damage, so one attacker only cancels the repair.
  Two attackers, firing every round, net 1 point a round against the repair, so they can sink a moored Ship.
- The full Clue takes 12 rounds of staying (4 + 8). Leaving in the middle of a wait throws that wait away.

## Tests

```sh
cargo test -p rustdoit-lucarchive-island2
```

The tests cover the six berths, the 4- and 8-round waits, the seeded weakening (radius 5 to 7 for a
Within 3 Clue), the reset when leaving, the every-round repair, the rivals' history, and property tests
for valid weakenings and deterministic answers.
