# Result: first Admiralty tests reviewed and extended

## Bugs fixed
- `conflict_order.rs` / `rotation_happens_before_filtering`: it used round 2,
  where "rotate then filter" and "filter then rotate" give the same list, so it
  could never fail. Now round 3, with the wrong result written out and `assert_ne!`.
- `broken_ships.rs` / `seen`: waited a fixed 100 ms for the Ship threads to
  report, a race on a slow machine. Now the test drops its own `Sender` and reads
  until the channel disconnects (every scripted Ship returned), with a 5 s guard.
- `fake/mod.rs`: `Declare` by a Ship with no position counted as being on the
  Treasure (`unwrap_or(TREASURE)`); now only a Ship really on the Treasure wins.
  The doc of `seen` described another function.
- `mail_limits.rs`: an unused `mod fake;` compiled the whole fake for nothing.

## Tests strengthened
- `silent_ships_hold_and_the_game_ends_on_time`: both modes, every round opened once.
- `game_over_is_sent_exactly_once_to_every_ship`: checks that the declaration
  ends the game in round 2 and that `GameOver` names the last round.
- `guessed_tokens_are_rejected_and_vanished_ships_hold`: a forged `Declare` never wins.
- `mail_limits_count_characters_and_reject_the_whole_submission`: also checks
  that refused letters are not delivered and accepted ones are.
- `stale_token_and_wrong_round`: also a future round, and its letters are dropped.
- `a_sunk_ship_is_skipped_and_never_opened_again`: the immediate
  `GameOver(Sunk)` with no outcome and no `RoundResult`, `TargetHasSunk` for the
  later shooters, a submission from the wreck sends nothing.
- Property test: a Ship told the end of the game while afloat gets the last
  `RoundResult` first and an outcome; a sunk one no outcome; the record keeps
  the mode of every round.

## New tests (49 → 66)
- conflict order: `protocol_example_rotates_as_written`,
  `the_first_slot_of_a_sunk_ship_passes_to_the_next_in_the_full_list`,
  `the_filter_is_asked_about_every_ship_once`;
- mail: `in_one_letter_clues_are_checked_before_characters`,
  `the_first_bad_letter_gives_the_reason`, `a_huge_outbox_or_text_is_refused_without_trouble`,
  `the_recipient_is_not_a_mail_limit`, `mail_within_limits_agrees_with_check_mail`;
- rounds: `only_the_first_submission_counts`, `a_ship_that_is_not_open_cannot_submit`,
  `letters_carry_the_real_sender_and_undeliverable_ones_are_dropped`,
  `a_letter_to_a_ship_sunk_this_round_is_dropped`, `nothing_is_sent_after_the_game_is_over`,
  `a_generation_error_is_reported_not_panicked`;
- broken Ships: `six_panicking_ships_still_reach_the_round_cap`,
  `six_vanished_ships_do_not_wait_for_deadlines`, `missing_ships_hold_every_round`.

No bug was found in `admiralty/src/`: every new test passed on the first run.

## Validation
- `cargo fmt --all --check`: ok
- `cargo clippy -p admiralty --all-targets -- -W clippy::pedantic -D warnings`: ok
- `cargo test -p admiralty`: 66 passed (8 + 25 + 15 + 18), 3 runs in a row.

## Questions and answers
- Q: Check the Admiralty tests, find and fix bugs, add tests where needed,
  comment the code. A: done as above; comments are in English like the rest of
  the repo. The code was written with the help of Claude (AI assistant).
