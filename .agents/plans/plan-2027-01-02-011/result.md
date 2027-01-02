# Result: fix Broker desertion penalty and unmoored ship refusal bugs

## Changes

### `islands/harmeetsingh-broker/src/lib.rs`

- Fixed the bug where a ship leaving after receiving the weak clue waited 7 rounds instead of 5 upon returning:
  - Added `got_answer_this_visit: bool` to `ShipHistory` (reset to `false` in `moor`, set to `true` in `ask_clue` when a clue is delivered).
  - Updated `leave_berth` to skip the early-departure penalty when `got_answer_this_visit` is `true`.
- Fixed the bug where a ship that had already left was told to `Wait` instead of being `Refused`:
  - Added an early `if !self.moored.contains(&ship) { return IslandResponse::Refused; }` check at the start of `ask_clue`.

## AI-generated parts

- Both bug fixes in `islands/harmeetsingh-broker/src/lib.rs` (prompt: `"sistemamio i bug che mi hai detto sopra"`).

## Validation

- Fixes applied to `islands/harmeetsingh-broker/src/lib.rs` (pending/confirmed via `cargo fmt --all`, `cargo clippy -p rustdoit-harmeetsingh-broker --tests`, and `cargo test -p rustdoit-harmeetsingh-broker`).