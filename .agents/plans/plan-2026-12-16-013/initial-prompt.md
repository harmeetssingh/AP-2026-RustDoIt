in ship/src/crew/digger.rs make the doc comments short and clear. say when the digger proposes something: one candidate left we sprint there and declare, 2 to dig_max left we try them in the order of best_order, otherwise nothing. dont change the logic and dont commit, i will do it

then add tests at the bottom. use test_utils memory and map, build the routes with compute::routes::arrivals from mem.here() and pass them in a Context with Stopwatch::unlimited:
many candidates give no proposal
one candidate and we are on it gives Declare with rule Declare
one candidate far away gives Move or Hold with rule Sprint and cost = time to get there
standing on one of 2 candidates gives Declare with rule Dig
3 candidates and not on them gives rule Dig and a move towards one
a candidate walled by cliffs gives no proposal

keep it simple, short tests with clear names. for empty checks use assert_eq with len 0, not assert is_empty. save the plan as 012. run fmt, tests and clippy pedantic with D warnings on my machine, not on a copy
