//! Formatting for the end-of-game summary.

use std::fmt;

use admiralty::protocol::{Outcome, ShipStanding};
use common::shared::Round;

/// The end of a game, as printed for people.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Summary {
    /// The last round played.
    pub rounds: Round,
    /// The outcome, `None` if the game did not end.
    pub outcome: Option<Outcome>,
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "rounds played: {}", self.rounds)?;
        match &self.outcome {
            Some(Outcome::Declared { winner, treasure }) => write!(
                f,
                "winner: ship {} declared the Treasure at ({}, {})",
                winner.0, treasure.q, treasure.r
            ),
            Some(Outcome::RoundCap { ranking }) => {
                writeln!(f, "round cap reached, ranking:")?;
                write_ranking(f, ranking)
            }
            Some(Outcome::AllSunk { ranking }) => {
                writeln!(f, "every Ship sank, ranking:")?;
                write_ranking(f, ranking)
            }
            Some(other) => write!(f, "outcome: {other:?}"),
            None => write!(f, "no outcome"),
        }
    }
}

// one line per Ship, best first; the last line has no newline
fn write_ranking(f: &mut fmt::Formatter<'_>, ranking: &[ShipStanding]) -> fmt::Result {
    for (place, s) in ranking.iter().enumerate() {
        let fate = match s.sunk_round {
            Some(r) => format!("sunk in round {r}"),
            None => "afloat".to_owned(),
        };
        write!(f, "  {}. ship {}: {} clues, {fate}", place + 1, s.ship.0, s.full_clues)?;
        if place + 1 < ranking.len() {
            writeln!(f)?;
        }
    }
    Ok(())
}
