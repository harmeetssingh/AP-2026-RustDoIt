Work in the AP-2026-RustDoIt repo. Start from an up-to-date main and create the branch test/brain_stopwatch.

Follow AGENTS.md for the whole workflow, especially the AI-use declarations:
- create .agents/plans/plan-<yyyy-MM-dd>-<NNN>/ with the next free number;
- save this prompt verbatim in initial-prompt.md;
- write plan.md before touching any code;
- at the end write result.md with the changes, the checks you ran, and every question and answer from the conversation.
Also follow the other AGENTS.md rules: never modify code written by another git user, doc comments on every public item, no undocumented panics, atomic conventional commits.

Task: add unit tests to two files of the ship crate (rustdoit-ship):
- ship/src/brain.rs
- ship/src/bridge/stopwatch.rs
Put each set of tests in a #[cfg(test)] mod tests at the bottom of its file. Do NOT change the behaviour of Brain or Stopwatch: only add the test modules. If a test shows a real bug, do not fix it: keep the test, mark it #[ignore = "<reason>"], and describe the bug in result.md with the steps to reproduce it.

Read first, so the tests match the real behaviour:
- ship/src/brain.rs (new, decide, first_legal, record_result, send_failed, game_over)
- ship/src/bridge/stopwatch.rs (start, unlimited, remaining, expired)
- ship/src/bridge/mod.rs (how sail/handle use Brain and Stopwatch)
- ship/src/bridge/guard.rs (what guard::check rejects, and that it reads mem.state.round for the wind)
- ship/src/lookout.rs (what on_round_open / on_round_result change in the State)
- ship/src/memory/ and ship/src/tuning.rs
- ship/src/test_utils.rs: reuse cell(), map(), memory(), view(); do not modify it (it is not mine).

Style, which matters more than brevity:
- Tests must be readable and self-describing: someone who reads only the test names and their doc comments should understand what Brain and Stopwatch promise.
- Each test name states the rule it checks. Each test has a one- or two-line doc comment with the rule and, when there is one, the section of main.pdf / protocol.pdf it comes from.
- Put repeated setup in clearly named helpers inside the test module, for example: brain_on(map, wind_seed), one_island_sea(), view_of(brain), proposal(action, rule), open_move_from_start(brain, round).
- Every test has the same shape: setup, the situation, what must happen.
- No magic numbers: named constants or values read from Tuning/Params.
- Deterministic only: no real sleeps longer than a few milliseconds, fixed seeds. For time-based Stopwatch tests use deadline 0 for "already expired" and a large deadline for "not expired"; if a short sleep is really needed, keep it tiny and give the margins a named constant, so the test is never flaky.

Cases to cover (at least these; add others you find useful):

Stopwatch
1. start(0, budget) is expired immediately and remaining() is zero.
2. start with a large deadline is not expired right away and remaining() is positive and not more than the budget share of the deadline.
3. The budget share is respected: with share 50% of 1000 ms, remaining() right after start is at most 500 ms.
4. unlimited() is never expired, even after a short sleep.
5. A share above 100% or a deadline of u32::MAX never panics (saturating arithmetic).
6. remaining() never grows over time.

Brain — decide
7. Holds when the stopwatch has already expired.
8. Holds when the view says the ship is sunk (ShipStatus::Sunk).
9. With an island to reach, it sends something other than Hold.
10. Records the action it sends in mem.state.last_action (the only write to memory outside the lookout).
11. Calls the lookout: after decide, mem.state.round and mem.state.position match the view.
12. Never sends a Move into a cell occupied by a visible ship (put a rival on the first cell of the route).
13. Deterministic: two brains built from the same Welcome, given the same views and rounds, return the same actions.

Brain — first_legal (private: test it from the tests module in the same file)
14. A proposal the guard rejects is skipped and the next one is sent.
15. If the guard rejects every proposal, the result is Hold.
16. The first legal proposal is sent as it is, even when others follow. (Remember the guard reads mem.state.round for the wind: set it, and say so in a comment.)

Brain — results and end of game
17. record_result with the current round updates the State through the lookout (for example a Moored event sets moored and mooring).
18. record_result for a round that is not the current one does not panic.
19. send_failed and game_over (with and without an Outcome, for each EndReason you can build) do not panic.

Before finishing, all of these must pass:
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets -- -D warnings
- cargo test --workspace

At the end commit on the branch test/brain_stopwatch with a message like "test(ship): add brain and stopwatch tests". Do not push and do not open a PR: I will do that.
