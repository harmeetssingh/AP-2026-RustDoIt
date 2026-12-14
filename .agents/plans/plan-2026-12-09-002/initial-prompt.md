generation.rs is too long, lets split it in more files to make easier reviewing it
don't change the logic, names, comments or tests. Keep generation.rs next to the generation/ folder.

A list of what to put on each file: 
- generation.rs: World, IslandSpec, MAX_ATTEMPTS, generate, generate_attempt, build_world,
  generate_seeds, forbidden_cells
- generation/islands.rs: place_islands, grow_islands, is_free, can_grow_into, room_for_cliffs, free_around
- generation/hazards.rs: place_cliffs, place_rocks
- generation/water.rs: water_connected, could_split_water
- generation/treasure.rs: place_treasure, next_to_cliff
- generation/clues.rs: the clue builders, make_clues, candidate_clues, best_clue, is_solvable

Moved functions become pub(super), each new file gets a short //! line, and tests.rs stays where
it is (just fix the imports)
Don't touch lib.rs or wg.rs
