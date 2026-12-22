# Plan: the ship against the group's real islands (D5, spec v1.5 §5.13)
1. `ship/Cargo.toml` dev-dependencies: the islands that implement the Common Code `Island`:
   gill-islands (Huss, Pu), lucarchive-island1 (Mesiano), tommasocattelan-granny,
   tommasocattelan-mother-in-law. hs's islands are left out: they use their own Cell/ShipId.
2. Helper `real_islands(sea, seed)`: one real island per TestIsland, in turn, with the clue
   of the island it replaces, built with `Island::new(IslandInit { clue, seed, params })`.
3. The four tests of §5.13 plus one for the helpers.
