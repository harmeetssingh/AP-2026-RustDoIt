in ship/src/compute/routes.rs make the doc comments better, short and clear. explain the idea of arrivals: a search one round at a time where the wind closes one direction each round, waiting is allowed so a reached cell stays active and is tried again later, forbidden counts only for the first move, rocks only if rocks_ok. also say how first_step walks the parents back. dont change the logic

then add tests at the bottom using test_utils cell and map:
first_step from the start cell is Arrived
every route step goes to a water neighbour and never against the wind of that round
following first_step round by round you arrive exactly in time(goal) rounds, try a few wind seeds and goals
a cell surrounded by cliffs has no time
forbidden blocks only the first move
rocks are avoided when rocks_ok is false
nearest picks the lowest time and on a tie the lowest index
route_start gives the first n cells of the route in order

keep it simple, each test short with a clear name. save the plan in .agents/plans like the readme says. fmt, tests and clippy pedantic with D warnings must pass. dont commit, i will do it.
do not commit the new code
