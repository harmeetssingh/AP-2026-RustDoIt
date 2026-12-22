# Result

## Changes
- `ship/src/logbook.rs`: `Logbook` with `new`, `me`, `welcome`, `decision`, `discard`,
  `result`, `warning`, `end`; `action_name`, `rejection_name`, `response_name`.
- `ship/tests/logbook.rs`: one test checking one info decision line per round, rejections
  and Guard discards at warn, island answers at info, events and letters at trace, the
  letter text never written, `dir: recv`/`dir: send` from the Common Code, no wind seed and
  no clear token.

## Validation
- On `main` 8383a2f (with the Guard, #29): `cargo fmt --all --check`, `cargo clippy
  --workspace --all-targets -- -W clippy::pedantic -D warnings` and `cargo test --workspace
  --all-targets` all pass; the logbook test passes.

## Questions and answers
- Q: Does `phrase` need the Guard or Tommaso's Memory? A: No, it only takes a `Reason`.
- Q: Review: bugs, spec, rules? A: No bugs; every row of §5.10 is followed. Notes:
  `welcome` uses `round: None` because no round is open yet; `result` takes `_mem` for the
  Brain's call; the `Event::Answered` arm in `event_fields` is unreachable but keeps the
  `match` complete, so a new event is a compile error.
