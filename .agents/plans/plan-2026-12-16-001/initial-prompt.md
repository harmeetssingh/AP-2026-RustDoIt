in ship/src/test_utils.rs make two helpers for tests, cell(q, r) and map(radius, special cells) that gives a DefaultMap all Clear except the special ones. put cfg test on the module

then in ship/src/memory/sea_map.rs add tests at the bottom using them. check admissible cells on a small map with an island a cliff and a rock, a 2 cell island has 8 berths, neighbour is symmetric and direction agrees, open_courses has always 5 open over 200 rounds, start is the right corner for each ship and 0,0 for a wrong id

also make the comments in sea_map better, short and clear, saying what each thing does and why when its not obvious (like why admissible skips cells near land and corners). dont change the logic

keep it simple. fmt, tests and clippy pedantic with D warnings must pass
