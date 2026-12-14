//! The WG defines no game record (its `logging` crate leaves it out of scope),
//! so this one stays ours. The record holds the game seed, so it is returned
//! as a value and never logged: Ships share the process and could read the
//! logs to find the Treasure.

use common::shared::{Params, Round, Seed, ShipId};

use crate::protocol::{Action, Chart, Letter, Report, TurnMode};

/// An action as applied (a late, silent or refused Ship is recorded as `Hold`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Applied {
    /// Who.
    pub ship: ShipId,
    /// What was applied.
    pub action: Action,
}

/// One round, in application order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoundRecord {
    /// Round.
    pub round: Round,
    /// Mode it was played in.
    pub mode: TurnMode,
    /// Applied actions, in order.
    pub applied: Vec<Applied>,
    /// Accepted letters with their real sender, in conflict order, including
    /// the ones dropped at delivery (to oneself, to a sunk or unknown Ship).
    pub letters: Vec<(ShipId, Letter)>,
}

/// Enough to replay a game exactly.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GameRecord {
    /// Game seed, secret while the game runs.
    pub seed: Seed,
    /// Parameters.
    pub params: Params,
    /// One entry per round.
    pub rounds: Vec<RoundRecord>,
}

impl GameRecord {
    /// An empty record.
    #[must_use]
    pub fn new(seed: Seed, params: Params) -> Self {
        Self {
            seed,
            params,
            rounds: Vec::new(),
        }
    }
}

/// Reports of a game, one list per round.
pub type Reports = Vec<Vec<Report>>;

/// Whether a letter from `from` to `to` is delivered at the end of the round.
///
/// Dropped (Protocol, "How they travel": delivery is not guaranteed): a letter
/// to oneself, to an id that is not one of the six Ships, or to a sunk Ship.
/// The engine and [`replay`] use this same rule, so `Chart::learn` sees the
/// same letters in both.
#[must_use]
pub fn deliverable<C: Chart>(chart: &C, from: ShipId, to: ShipId) -> bool {
    to != from && ShipId::ALL.contains(&to) && !chart.is_sunken(to)
}

/*Regenerates the Chart from the seed and repeats the engine's calls in the
same order: every applied action (`validate` then `apply`), then
`advance_round` unless an action ended the game, then `learn` for every
delivered letter. A refused action is skipped instead of panicking, so a
divergence shows up as different reports.*/
/// Replays `record` on a fresh Chart and returns the reports of every round.
///
/// Never panics, whatever the record contains.
///
/// # Errors
/// The Chart's generation error.
pub fn replay<C: Chart>(record: &GameRecord) -> Result<Reports, C::GenError> {
    let mut chart = C::generate(record.seed, &record.params)?;
    let mut out = Vec::new();
    for round in &record.rounds {
        let mut reports = Vec::new();
        let mut over = false;
        for a in &round.applied {
            if let Ok(v) = chart.validate(a.ship, &a.action) {
                reports.extend(chart.apply(v));
            }
            over = chart.outcome().is_some();
        }
        if !over {
            reports.extend(chart.advance_round());
        }
        for (from, letter) in &round.letters {
            if !letter.clues.is_empty() && deliverable(&chart, *from, letter.to) {
                chart.learn(letter.to, &letter.clues);
            }
        }
        out.push(reports);
    }
    Ok(out)
}
