# Plan: Logbook (C2, spec v1.5 §5.10)

1. `ship/src/logbook.rs`: the `Logbook` writes with the Common Code `logging` crate on the
   target `ship::<id>`, context `LogContext { source: Ship(me), round, dir: None, ship: Some(me) }`.
2. One method per row of the §5.10 table, with its level, fields and text:
   `welcome`, `decision`, `discard`, `result`, `warning`, `end`.
3. Helpers for the log fields: `action_name`, `rejection_name` (complete `match`, no `_`,
   because `Rejection` is not `#[non_exhaustive]`), `response_name` (`_ => "Unknown"`).
4. Never in the log: the round token, the wind seed, the game mode, the text of letters.
5. Depends on `Memory` (Tommaso), `Proposal`/`Rule`/`Reason` (Luca), `phrase` (hs) and
   `Discard` from the Guard (C1).
6. `ship/tests/logbook.rs`: `logging::init_with` with an in-memory writer, as §5.10 asks.
   A 5-round game on the bench with a Hold-only ship (so the Common Code logs
   `dir: recv` and `dir: send`), then the Logbook of ship 3 called by hand. One test only,
   because the `tracing` subscriber is installed once per process.
