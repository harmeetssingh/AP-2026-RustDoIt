# Plan: integration tests

The plan to 31 December asks for 20 full games with the bought Ships, both
turn modes, fixed seeds; done when there is no panic, every game ends and the
results are reproducible. The bought Ships are not on `main` yet, so the games
run with our Ships first, and the bought fleet is added in one line later.

## Steps
1. `admiralty/tests/games.rs`, on our Chart (`GroupRoster`) with real Ships on
   their own threads, `Params::default()`.
2. 10 fixed seeds × 2 turn modes × 2 fleets: six of our Ships; five of ours
   and a `mailer` that sends a letter with a Clue every round, so `learn` is
   replayed on the real Chart too (our Ships send no letters).
3. Each game: no panic on any thread (a panic hook counts them, because a
   panicking Ship only holds), at least one round and at most the round cap,
   an outcome, at least one action that is not `Hold`, the mailer's letters in
   the record, and the replay equal to the history round by round.
4. The same seed played twice gives the same record and history.
5. `fleets()` is where the bought fleet goes once `bought-ships` is merged.
6. fmt, clippy, tests ×3, on `main` at `1092a0b` (Common Code `ab2cbfa`).
