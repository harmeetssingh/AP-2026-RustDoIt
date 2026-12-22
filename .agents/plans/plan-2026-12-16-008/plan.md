# Plan: ship contract tests (`ship/tests/contract.rs`)

## Goal

Integration tests that check that `RustDoItShip` respects the protocol with the
Admiralty (not its strategy). The test plays the Admiralty over the real Common Code
channels; the ship runs in its own thread with
`thread::spawn(move || RustDoItShip::new(channels).run())`.

Only file touched: `ship/tests/contract.rs` (plus this plan folder).

## What the Common Code API lets the Admiralty observe

- `generate_all_channel_managers::<DefaultMap>(capacity)` gives the
  `AdmiraltyChannelManager` and one `ShipChannelManager` per `ShipId`.
- `send_to_ship(RoundOpen)` registers the open round with its deadline and first drains
  the ship's channel; `receive_from_ship` waits until that deadline and returns only the
  first `Submit` naming the open round. Every other `Submit` is discarded silently
  (protocol §7.3: "submissions for closed rounds are discarded").
- So duplicates and stray `Submit`s are not observable. **Decision (asked to the user):
  check only what the Admiralty can observe**: each open round gets one `Submit`, with
  its round and token, before the deadline; document the limit in the doc comments and
  in `result.md`.
- `receive_from_admiralty` on the ship side is a blocking `recv()`: dropping the
  Admiralty manager disconnects it.

## Fixtures (named constants, no magic numbers)

- `MAP_RADIUS = 4`, a disc of `Terrain::Clear` built with `DefaultMap::try_new`.
- `Params::default().with_archipelago_radius(MAP_RADIUS)`.
- `ROUND_COUNT = 10`, `SHORT_DEADLINE_MS = 100`, `ANSWER_TIMEOUT` (2 s, used as
  `deadline_ms` of the normal rounds, so `receive_from_ship` never waits longer),
  `SHUTDOWN_TIMEOUT` (2 s), `POLL_INTERVAL` for the join loop, `CHANNEL_CAPACITY`.
- `OUR_SHIP = ShipId(0)`; one test runs every `ShipId`.
- A `Positions` `KeyedSource` (as in the bench) for the `ShipView`: the ship sits on its
  corner with full hull.

## Helpers

- `Admiralty` struct holding the channel manager, our `ShipId`, the map, the token
  counter and the last token, with methods:
  - `start_ship()` / `start_ship_as(id)` → `(Admiralty, JoinHandle<()>)`;
  - `send_welcome()`, `open_round(round)`, `open_round_with_deadline(round, ms)`,
    `send_empty_result(round)`, `send_result(round, inbox, rejected)`,
    `finish_game(round)`, `send_game_over(round, reason, outcome)`, `hang_up(self)`;
  - `expect_submit(round) -> Action`: receives the `Submit`, asserts round and token,
    and always checks the outbox with `assert_valid_mail` (so rule 8 holds in every test);
  - `play_rounds(rounds)` for the open → submit → result loop.
- `assert_ship_stops(handle)`: polls `is_finished` up to `SHUTDOWN_TIMEOUT`, then
  `join` and asserts no panic.
- `assert_valid_mail(outbox, me)`: `MAX_LETTERS`, `MAX_CLUES`, `MAX_CHARACTERS`
  (counted in `char`s), never addressed to `me`.

## Tests (each: setup / what the Admiralty does / what the ship must do)

1. `answers_hold_when_a_round_opens_before_welcome`
2. `answers_every_round_once_with_its_round_and_token`
3. `answers_within_the_deadline`
4. `stops_after_game_over`
5. `stops_when_the_admiralty_hangs_up`
6. `ignores_a_round_result_without_a_round_open`
7. `survives_a_second_welcome`
8. `sends_valid_mail_only` (plus the check inside every `expect_submit`)

Extra, suggested by the protocol:

9. `plays_under_any_ship_id_it_is_given` (protocol §5.2: params and identity are
   delivered, not assumed).
10. `keeps_answering_after_a_rejection` (main §7.5: a rejected ship keeps playing).
11. `survives_lying_letters_in_its_inbox` (main §6.5, protocol §11.2: letters may lie).
12. `stops_after_sinking_without_an_outcome` (protocol §7.1: `GameOver { Sunk, None }`
    mid-game lets the thread stop).

## Validation

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace` (run the contract tests several times to look for flakiness)
- If a test fails because of the ship, mark it `#[ignore = "..."]` and document it.

## Commit

Branch `test/feat-contract`, conventional commits: `test(ship): add contract tests`
and a `docs` commit for the plan folder. No push, no PR.
