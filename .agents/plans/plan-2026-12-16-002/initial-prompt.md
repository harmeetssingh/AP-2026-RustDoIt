in ship/src/memory/beliefs.rs make the doc comments better, short and clear, say what each thing doe. dont change the logic of the code
then add a tests module at the bottom, use cell and map from test_utils to build a small sea map and Beliefs from it admissible cells

tests i want (T is the list of candidate cells where the treasure can be):
pick a treasure cell from the admissible ones, give a few island clues that are true for it (like Within around a cell with a radius that reaches it), after each clue the treasure is still in candidates and n never grows
exclude one candidate cell, n goes down by exactly one and contains gives false for it
give a clue that no cell can satisfy, add_island_clue returns false and candidates stay the same as before
mark_full on one island makes is_full true only for that island, has_clue is false before any clue and true after one
record_external with a letter clue does not change candidates

each test short with a clear name

keep it simple. save the plan in .agents/plans like the readme says. fmt, tests and clippy pedantic with D warnings must pass

dont commit
