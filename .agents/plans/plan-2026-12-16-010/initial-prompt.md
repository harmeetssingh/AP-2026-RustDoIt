Work in the AP-2026-RustDoIt repo, starting from the current branch.

Follow AGENTS.md for the whole workflow, especially the AI-use declarations:
- create .agents/plans/plan-<yyyy-MM-dd>-<NNN>/ with the next free number;
- save this prompt verbatim in initial-prompt.md;
- write plan.md before touching any code;
- at the end write result.md with the changes, the checks you ran, and every question and answer from the conversation.
Also follow the other AGENTS.md rules: never modify code written by another git user, doc comments on every public item, no undocumented panics, atomic conventional commits.

Task: write the unit tests of ship/src/crew/navigator.rs, in a #[cfg(test)] mod tests at the bottom of the file. The Navigator is already implemented; do NOT change its behaviour, only add the test module. If a test shows a real bug in the Navigator, do not fix it: keep the test, mark it #[ignore = "<reason>"], and describe the bug in result.md with the steps to reproduce it.

Read first, so the tests match the real behaviour:
- ship/src/crew/navigator.rs (propose, at_island, tour, defence, escape, move_away, best_new_island, paused, estimate_wait)
- ship/src/crew/mod.rs (Context, Proposal, Rule, Reason, towards)
- ship/src/memory/ (Memory, SeaMap, Beliefs, State, IslandSeen, PendingWait)
- ship/src/compute/routes.rs (arrivals, Arrivals)
- ship/src/tuning.rs
- ship/src/test_utils.rs: reuse cell(), map(), memory() and view(); do not modify this file (it is not mine).

Style, which matters more than brevity:
- Tests must be readable and self-describing: someone who reads only the test names and their doc comments should understand what the Navigator does.
- Each test name states the rule it checks. Each test has a one- or two-line doc comment with the rule and, when there is one, the section of the spec (main.pdf / protocol.pdf).
- Put repeated setup in clearly named helpers inside the test module, for example:
  - propose_at(nav, mem, round) -> Vec<Proposal>: computes arrivals from mem.here() with mem.horizon() and the visible ships as forbidden cells, builds the Context with an unlimited Stopwatch, calls propose;
  - place_ship(mem, cell), moored_at(mem, island), waiting_for(mem, island, until_round), hit_by(mem, ship, round), ship_in_sight(mem, ship, cell), seen_waits(mem, island, &[..]), refused_until(mem, island, round), give_clue(mem, island, clue), mark_full(mem, island);
  - proposal_with(rule, &proposals) -> Option<&Proposal> to find the proposal of a given rule.
  Build the State by setting its fields directly; do not go through the lookout.
- Every test has the same shape: setup, the situation, what the Navigator must (or must not) propose.
- No magic numbers: named constants or values read from Tuning/Params (mem.tuning.confirm_wait_max, params.bombard_range, ...).
- Deterministic only: fixed seeds. Where the wind matters, loop over a fixed range of seeds, or pick a round in which the needed course is open (sea_map.open_courses(round)), and say so in a comment.
- Small maps (radius 4–6) with islands and rocks placed by hand so the expected answer is obvious from the setup.

Cases to cover. Keep the ones marked (earlier) — they are the ideas of the tests I had before; add the others and any more you find useful.

Island tour
1. (earlier) Picks the island with the cheapest berth given the wind: over several seeds, the chosen island is the one whose nearest berth has the smallest arrival time.
2. (earlier) Moor is proposed only when we stand on a berth of the island; one cell away it proposes a Move towards it.
3. (earlier) Islands without a clue come before islands whose clue is not full.
4. (earlier) No island on the map: no proposal.
5. (earlier) The current target is kept across rounds unless another island saves more than 2 rounds; it switches when it saves more.
6. (earlier) While moored, the tour never proposes Moor from the current cell.
7. Paused islands (state.islands[i].retry_from > round) are skipped; they come back once the pause ends.
8. Unreachable islands (no berth reachable within the horizon) are never chosen.
9. Reason::ToIsland reports the voyage rounds (time to the berth), not the total cost.
10. Islands already confirmed are skipped in the second tier, but come back as a last resort when more than one candidate cell is left.

At the island
11. (earlier) Moored without a clue: AskClue.
12. (earlier) After Wait(n): Hold while rounds are left (Reason::Waiting with the right `left`), AskClue once ask_from_round is reached.
13. (earlier) The confirming AskClue is sent even with other ships in sight.
14. (earlier) A long wait without a clue makes the ship leave (no AtIsland proposal) when another island costs less than half the remaining wait; a short wait keeps it.
15. (earlier) Last resort: with no new island left and more than one candidate cell, it keeps asking AskClue until the clue is full.
16. (earlier) An island that refused us is paused: no AtIsland and no tour towards it before retry_from.
17. The confirming AskClue is sent only once per island (second time only as a last resort).
18. With a full clue, no AtIsland proposal.
19. With a clue and a wait longer than confirm_wait_max, it leaves only if an alternative costs less than the remaining wait.

Defence and escape (main §5.5: react to shots, not to nearby ships)
20. (earlier) Mooring defence: moored, hit in the last round by a rival in range, and the hull cannot hold until the clue arrives → cast off with Rule::MooringDefence.
21. (earlier) With the clue already in hand, cast off under fire.
22. (earlier) Escape moves away: not moored and hit in the last round → a Move that increases the distance from the shooter.
23. No defence without being hit, even with a rival right next to us.
24. Hit by a single rival that cannot sink us before the clue arrives: stay moored.
25. Two threats in range: always cast off.
26. An older hit (two or more rounds ago) triggers neither defence nor escape.
27. Escape away from the shooter's last sighting; when the shooter was never seen, away from the visible ships.
28. No escape and no defence when there is no free neighbour to move to (no proposal, no panic).

move_away
29. (earlier) Never against the wind: over several seeds and rounds, no Navigator proposal is a Move in the closed direction.
30. Never onto a rock, never onto a cell occupied by a visible ship.
31. Picks the free neighbour farthest from the threats; on a tie the one seen by fewer threats, then the lowest index.

towards (used by the tour)
32. (earlier) A visible ship within bombard range on one of the next two cells of the route is shot (Action::Bombard on it) instead of moving.
33. A ship on the route but out of range, or further than two cells along it, is not shot.

estimate_wait (through the tour cost or directly)
34. Uses the last wait seen at that island.
35. Else the average of the first waits seen at the other islands.
36. Else round_cap / (4 × island_count).

General
37. No proposal at all when our position is not water on the sea map (mem.here() is None).
38. Determinism: same memory and same round give exactly the same proposals, in the same order, on two separate Navigator instances.
39. Every proposal has a cost and a reason consistent with its rule (Mooring/AskingClue/Confirm/Waiting with AtIsland, ToIsland with IslandTour, MooringDefence with MooringDefence, Escape with Escape).

Before finishing, all of these must pass:
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets -- -D warnings
- cargo test --workspace

At the end commit on a new branch test/navigator with a message like "test(ship): add navigator tests". Do not push and do not open a PR: I will do that.
