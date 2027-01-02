# Plan: fix Broker desertion penalty and unmoored ship refusal bugs

Scope: `islands/harmeetsingh-broker/src/lib.rs`.

## Rules

- Keep changes minimal and strictly limited to the two reported bugs in `Broker`.
- Preserve existing island rules (2 berths, weak clue at 2 rounds, full clue at 5 rounds, `+2` desertion penalty capped at 2 times).

## Steps

1. Track whether a ship has already received an answer during its current mooring so leaving after the weak clue does not trigger a desertion penalty (5 rounds instead of 7 on return).
2. Refuse `ask_clue` calls from ships that are not currently moored instead of returning `Wait`.
3. Validate with `cargo fmt`, `cargo clippy`, and `cargo test` on `rustdoit-harmeetsingh-broker`, then write `result.md`.