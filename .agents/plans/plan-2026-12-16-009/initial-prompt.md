in ship/src/lookout.rs make the doc comments better, short and clear. dont change the logic and dont commit, i will do it

then add tests at the bottom. first add to test_utils two helpers: memory(map, wind_seed) that builds a Memory of ship 0 with default params on the map radius, and view(position, moored, others) that builds a ShipView of ship 0 afloat with the other ships at their cells (a small struct that implements KeyedSource for the positions)
tests i want:
on_round_open copies position hull and moored, fills visible with the other ships and saves sightings, an older round is ignored
not moored clears mooring and wait
Respond adds the clue to beliefs, Wait sets the pending wait with ask_from_round = round + n, NothingMore marks the island full, Refused adds a refusal and sets retry_from
Moored sets mooring and counts it
Declared on a cell removes it from the candidates
Fired at us sets hit_by, Sunk of us sets sunk
a letter and loot go to externals and dont change the candidates
NoBerth after a Moor action adds a refusal with retry_from = round + mooring_pause

keep it simple, each test short with a clear name. save the plan in .agents/plans like the readme says. fmt, tests and clippy pedantic with D warnings must pass
