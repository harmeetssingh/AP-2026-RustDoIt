# Plan: README for two islands (lucarchive)

## Scope
- Create `islands/lucarchive-mesiano-island/README.md` (package `rustodit-lucarchive-island1`).
- Create `islands/lucarchive-isla-de-muerta/README.md` (package `rustdoit-lucarchive-island2`).
- No other file changes. No commit (not requested).

## Source of truth
- `src/lib.rs` and `tests/` of each island, read in full.
- Common Code pinned at rev `ab2cbfa` (Cargo.lock): `Params::default()` gives `bombard_damage = 1`,
  `hull_strength = 3`, `archipelago_radius = 12`. Island trait docs (`src/islandtrait/src/island.rs`)
  for `leave_berth`.
- Chart (`chart/src/round.rs`, `chart/src/apply.rs`): repair is called every round for moored Ships and
  capped at full hull; a bombard is one shot per Ship per round and removes `bombard_damage`.

## Mesiano facts (from code)
- 1 berth. Mooring again while moored is refused.
- Weakened Clue after 3 rounds (`WAIT_TIME`), weakened by `FIRST_ANSWER_WEAKENING = 2`.
  If that weakening is impossible, the first answer is the full Clue.
- Full Clue 3 more rounds later (`waited` reset to 0), then `NothingMore`.
- Leaving keeps the wait progress; rounds away do not count.
- Repair: 1 hp (`REPAIR_HP`), once per Ship for the whole game.
- History: rivals' visit rounds, requester excluded.

## Isla de Muerta facts (from code)
- 6 berths (`BERTH_SLOTS`). Mooring again while moored is refused.
- Weakened Clue after 4 rounds (`FIRST_WAIT`), weakening 2 to 4 steps chosen from the seed
  (`MIN_WEAKENING`..`MAX_WEAKENING`); tries smaller weakenings if needed.
- Full Clue 8 more rounds later (`FULL_WAIT`), then `NothingMore`.
- Leaving resets the wait; the weakened Clue already given is kept.
- Repair: 1 hp (`REPAIR_HP`) every round while moored.
- Sinking: with default params, one bombard = 1 damage, repair = 1 per round, so one attacker
  only cancels the repair; two attackers are needed.

## Checks
- Run `cargo test -p <package>` for both packages and confirm they pass before writing the README
  claims about tests.
- Count README lines (target about 35 max).

## Discrepancies to report (not written in READMEs)
- Mesiano `leave_berth` keeps the wait; the Island trait doc says leaving must reset it.
- Mesiano header comment "repairs only 1 hp on the first turn moored of a certain Ship": code
  repairs once per Ship for the whole game. Wording is ambiguous, not clearly wrong.
