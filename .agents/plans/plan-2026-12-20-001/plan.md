# Plan: review and extend the first Admiralty tests

Scope: `admiralty/tests/` on branch `test/admiralty-first` (conflict order, mail
limits, one `GameOver` per Ship, broken Ships hold). `admiralty/src/` is not touched.

1. Build and run the 49 tests on `main` + the branch (Common Code `275f3b6`).
2. Read each test against `admiralty/src` and the Protocol (Conflict order,
   Mail, Deadlines, Hostile input, GameOver) and list the bugs:
   tests that cannot fail, races, wrong comments, fake Chart shortcuts.
3. Fix them without changing what the tests are meant to prove.
4. Add the missing cases for the four topics of the plan to 31 December.
5. Comment every helper and every non-obvious test.
6. `cargo fmt --all --check`, `cargo clippy -p admiralty --all-targets -- -W clippy::pedantic -D warnings`,
   `cargo test -p admiralty` three times.
