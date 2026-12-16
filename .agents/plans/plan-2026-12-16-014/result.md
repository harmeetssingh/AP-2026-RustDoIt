# Result
- tests/mandatory.rs: 11 tests (ignored) + helpers_find_free_water (runs).
- fmt, clippy pedantic: clean on main 237b2e2 with the bench.
- With --ignored today: 5 pass (the ship holds, so nothing breaks), 6 fail with "no win", as expected.

## Review
- harmless_rival_near_island: the rival was 2 cells from one cell of the island, so it
  could stand next to the island; now it is 2 cells from the nearest cell of the island.
- water_at never gives a cell already taken by another still ship.
- still_ships_as_obstacles: the second ship always exists, next to the treasure.
- weakening_islands: clue weakened by 2 steps, like the group's real islands.
- nobody_writes: checks the match ends within the limit, without asking for a win.
- every assert has a message; the helper test covers the island ring and taken cells.
