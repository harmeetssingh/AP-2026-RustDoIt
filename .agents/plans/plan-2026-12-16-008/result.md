# Result: ship contract tests

## Changes

- New file `ship/tests/contract.rs`. No other code file touched; no new dependency.
  - 12 integration tests. The test plays the Admiralty over the real Common Code
    channels (`generate_all_channel_managers`), and `RustDoItShip` runs in its own
    thread with `thread::spawn(move || RustDoItShip::new(channels).run())`.
  - Fixtures: a radius-4 all-`Clear` disc built with `DefaultMap::try_new`,
    `Params::default().with_archipelago_radius(MAP_RADIUS)`, named constants for
    every timeout, deadline, round count and seed.
  - Helpers: `start_ship` / `start_ship_as`, an `Admiralty` struct with
    `send_welcome`, `open_round`, `open_round_with_deadline`, `expect_submit`
    (checks round, token and mail), `play_rounds`, `send_empty_result`,
    `send_result`, `finish_game`, `send_game_over`, `hang_up`; plus
    `assert_ship_stops` (polls `is_finished` up to `SHUTDOWN_TIMEOUT`, then `join`)
    and `assert_valid_mail`.
- Tests asked for: `answers_hold_when_a_round_opens_before_welcome`,
  `answers_every_round_once_with_its_round_and_token`, `answers_within_the_deadline`,
  `stops_after_game_over`, `stops_when_the_admiralty_hangs_up`,
  `ignores_a_round_result_without_a_round_open`, `survives_a_second_welcome`,
  `sends_valid_mail_only` (and every `expect_submit` checks the mail too).
- Extra tests suggested by the protocol: `stops_after_sinking_without_an_outcome`
  (protocol §7.1), `keeps_answering_after_a_rejection` (main §7.5),
  `survives_lying_letters_in_its_inbox` (main §6.5, protocol §11.2),
  `plays_under_any_ship_id_it_is_given` (protocol §5.2).

## Known limit (documented in the file header)

The Admiralty side of the Common Code drains the ship's channel before each
`RoundOpen`, and `receive_from_ship` returns only the first `Submit` that names the open
round, discarding every other one silently (protocol §7.3). So a duplicate `Submit`, or a
stray `Submit` after a `RoundResult` for a round never opened, cannot be observed with the
public API. As agreed with the user, the tests check what the Admiralty can observe: one
valid `Submit` (right round, right token, valid mail, before the deadline) for each round
opened.

Also note: the ship currently sends an empty outbox (`bridge::handle` still has a TODO
stub for the mail), so `sends_valid_mail_only` passes trivially today. It will start to
bite once the ship writes letters.

## Validation

- `cargo fmt --all -- --check`: passes.
- `cargo clippy --workspace --all-targets -- -D warnings`: passes.
- `cargo test --workspace`: passes (contract: 12 passed; the 1 ignored test is a
  pre-existing one in `bench_test.rs`).
- `cargo test -p rustdoit-ship --test contract` run 30 times in a row: 30/30 green, no
  flakiness seen. A full run takes about 0.06 s.
- No test needed `#[ignore]`: no ship bug found.

## Questions and answers

- **Q (Claude):** The Common Code's Admiralty API does not let the test see extra
  `Submit`s: `send_to_ship(RoundOpen)` drains the channel first, and `receive_from_ship`
  returns only the first `Submit` of the open round, silently discarding all others
  (protocol §7.3). How should tests 2 and 6 check "exactly one" and "no Submit"?
  Options: (a) only what is observable, documenting the limit; (b) count `Submit`s from
  the logs with `logging::init_with` into a buffer (depends on log format and `RUST_LOG`).
- **A (user):** "Solo ciò che si osserva (Recommended)".

## Notes

- Work started from the latest `origin/main` (`2c68c27`); the branch is
  `test/feat-contract`. Not pushed, no PR, as asked.
- The workspace was clean at the start (the `M ship/src/brain.rs` in the first status
  snapshot was no longer there), so nothing written by others was touched.
