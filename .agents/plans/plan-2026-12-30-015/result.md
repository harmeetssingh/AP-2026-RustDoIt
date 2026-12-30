# Result: README for two islands (lucarchive)

## Changes
- Added `islands/lucarchive-mesiano-island/README.md` (35 lines).
- Added `islands/lucarchive-isla-de-muerta/README.md` (35 lines).
- Added this plan directory (`initial-prompt.md`, `plan.md`, `result.md`) as required by `AGENTS.md`.
- No code changed. No commit made (not requested).

## Validation
- `cargo test -p rustodit-lucarchive-island1 -p rustdoit-lucarchive-island2`: all pass.
  - Mesiano (`rustodit-lucarchive-island1`): 17 passed.
  - Isla de Muerta (`rustdoit-lucarchive-island2`): 28 passed (including proptest cases).
- Numbers in the READMEs come from `src/lib.rs` or the tests. Damage figures (`bombard_damage = 1`,
  `hull_strength = 3`) come from `Params::default()` at the pinned Common Code rev `ab2cbfa`.
- Only the two README files and this plan directory are new. No other file changed.

## Choices made
- Plan directory: `plan-2026-12-30-015`, since the highest existing number was 014.
- The "Leaving early" behaviour of Mesiano is written as the code does it (wait kept), even though the
  Island trait doc says otherwise. See the discrepancy below.
- The Isla de Muerta sinking claim is stated for default parameters, because that is where the numbers come from.

## Discrepancies between comments and code (not written in the READMEs)
1. **Mesiano, `leave_berth` vs. the Island trait.** The trait doc (`src/islandtrait/src/island.rs`, at
   rev `ab2cbfa`) says: "If `ship` leaves before completing its wait, its waiting progress is reset."
   Mesiano keeps the progress and its test `waiting_is_kept_when_a_ship_leaves` checks that. Isla de
   Muerta follows the trait. This is a contract mismatch, not only a comment mismatch.
2. **Mesiano header, repair line.** "repairs only 1 hp on the first turn moored of a certain Ship" is
   ambiguous. The code repairs once per Ship for the whole game (`repaired` is never cleared), not once per
   visit. The test `a_ship_is_repaired_only_the_first_time` matches the code.

## Questions and answers
- None asked during the task.
