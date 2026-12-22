//! The logbook: the ship's decisions, with the `logging` crate. Owner: Majheaale
//! The Logbook writes on the target `ship::<id>` with the context
//! `LogContext { source: Ship(me), round, dir: None, ship: Some(me) }`: `dir` stays
//! `None` because the Logbook records decisions, not channel messages. The messages
//! (`dir: recv` and `dir: send`) are already logged by the Common Code, inside
//! `ShipChannelManager`. The Brain opens the round span, so the text does not repeat
//! the round.
//!
//! **Never in the log:** the round token, the wind seed, guesses about the game mode

use common::geometry::Map;
use common::islandtrait::island::IslandResponse;
use common::messages::messages::info_types::{Action, Delivered, EndReason, Outcome};
use common::shared::{Round, ShipId};
use common::views::{Event, Rejection};
use logging::{Fields, LogContext, Source};

use crate::bridge::guard::Discard;
use crate::crew::Proposal;
use crate::memory::Memory;
use crate::phrases::phrase;

/// Writes the ship's log on the target `ship::<id>`. Never the seed, never the token,
/// never the mode. Never panics.
#[derive(Clone, Copy, Debug)]
pub struct Logbook {
    me: ShipId,
}

impl Logbook {
    /// A Logbook for our ship.
    #[must_use]
    pub fn new(me: ShipId) -> Self {
        Self { me }
    }

    /// Our ship.
    #[must_use]
    pub fn me(&self) -> ShipId {
        self.me
    }

    /// The context of every line: our ship, the round, no direction.
    fn ctx(self, round: Option<Round>) -> LogContext {
        LogContext {
            source: Source::Ship(self.me),
            round,
            dir: None,
            ship: Some(self.me),
        }
    }

    /// An `info` line at the start: how many islands and how many candidate cells.
    pub fn welcome<T: Map>(&self, mem: &Memory<T>) {
        logging::info(
            self.ctx(None),
            Fields::default(),
            format!(
                "La Ciurma salpa: {} isole, {} celle candidate",
                mem.sea_map.islands().len(),
                mem.beliefs.n()
            ),
        );
    }

    /// An `info` line with the round's decision: the rule of the Code, the pirate phrase
    /// for the reason and how many candidates are left.
    pub fn decision<T: Map>(&self, mem: &Memory<T>, round: Round, choice: &Proposal) {
        logging::info(
            self.ctx(Some(round)),
            action_fields(&choice.action),
            format!(
                "{:?}: {} · candidates: {}",
                choice.rule,
                phrase(&choice.reason),
                mem.beliefs.n()
            ),
        );
    }

    /// A `warn` line for a proposal the Guard discarded.
    pub fn discard(&self, round: Round, proposal: &Proposal, discard: Discard) {
        let fields = Fields {
            action: Some(action_name(&proposal.action)),
            ..Fields::default()
        };
        logging::warn(self.ctx(Some(round)), fields, format!("Guard: {discard:?}"));
    }

    /// The lines of the `RoundResult`: the rejection (`warn`), the island answers
    /// (`info`), the other events and the letters (`trace`). The letters' text is never
    /// written: it can be long and it comes from others.
    pub fn result<T: Map>(
        &self,
        _mem: &Memory<T>,
        round: Round,
        events: &[Event],
        mail: &[Delivered],
        rejection: Option<Rejection>,
    ) {
        let ctx = self.ctx(Some(round));
        if let Some(r) = rejection {
            let fields = Fields {
                rejection: Some(rejection_name(&r)),
                ..Fields::default()
            };
            logging::warn(ctx, fields, "Rifiutata dall'Admiralty");
        }
        for event in events {
            if let Event::Answered { island, answer } = event {
                let fields = Fields {
                    island: Some(island.0),
                    response: Some(response_name(answer)),
                    ..Fields::default()
                };
                logging::info(ctx, fields, format!("L'isola {} risponde: {answer:?}", island.0));
            } else {
                logging::trace(ctx, self.event_fields(event), format!("{event:?}"));
            }
        }
        for letter in mail {
            let fields = Fields {
                other_ship: Some(letter.from.0),
                ..Fields::default()
            };
            logging::trace(ctx, fields, "Lettera ricevuta (ignorata)");
        }
    }

    /// A `warn` line with a warning from the ship.
    pub fn warning(&self, round: Round, text: &str) {
        logging::warn(self.ctx(Some(round)), Fields::default(), text);
    }

    /// An `info` line at the end of the game: victory, defeat or ranking.
    pub fn end(&self, round: Round, reason: EndReason, outcome: Option<&Outcome>) {
        let fields = Fields {
            reason: Some(reason.name()),
            ..Fields::default()
        };
        logging::info(self.ctx(Some(round)), fields, self.end_text(reason, outcome));
    }

    /// The text of the end-of-game line.
    fn end_text(self, reason: EndReason, outcome: Option<&Outcome>) -> String {
        match outcome {
            Some(Outcome::Declared { winner, treasure }) if *winner == self.me => {
                format!("Vittoria! Il tesoro era in ({}, {})", treasure.q, treasure.r)
            }
            Some(Outcome::Declared { winner, .. }) => {
                format!("Sconfitta: la nave {} ha trovato il tesoro", winner.0)
            }
            Some(Outcome::RoundCap { ranking } | Outcome::AllSunk { ranking }) => {
                match ranking.iter().position(|s| s.ship == self.me) {
                    Some(place) => {
                        let full = ranking.get(place).map_or(0, |s| s.full_clues);
                        format!("Classifica: {}° posto con {full} indizi pieni", place + 1)
                    }
                    None => String::from("Classifica: non ci siamo"),
                }
            }
            _ => format!("Partita finita: {}", reason.name()),
        }
    }

    /// The relevant fields of an event that is not an island answer.
    fn event_fields(self, event: &Event) -> Fields {
        let ship = |s: ShipId| Fields {
            other_ship: Some(s.0),
            ..Fields::default()
        };
        let island = |i: common::shared::IslandId| Fields {
            island: Some(i.0),
            ..Fields::default()
        };
        match event {
            // Who fires at us, or whom we hit.
            Event::Fired { by, target } => ship(if *target == self.me { *by } else { *target }),
            Event::Hit { target, .. } | Event::Missed { target } => ship(*target),
            Event::StruckRock { ship: s } | Event::Sunk { ship: s, .. } => ship(*s),
            Event::Inherited { from, .. } => ship(*from),
            Event::Moored { island: i } | Event::Repaired { island: i, .. } | Event::Visitors { island: i, .. } => {
                island(*i)
            }
            Event::Answered { island: i, answer } => Fields {
                island: Some(i.0),
                response: Some(response_name(answer)),
                ..Fields::default()
            },
            Event::AllianceFormed { proposer, accepter } => {
                ship(if *proposer == self.me { *accepter } else { *proposer })
            }
            Event::AllianceBroken { by, with } => ship(if *by == self.me { *with } else { *by }),
            Event::Declared { ship: s, cell } => Fields {
                other_ship: Some(s.0),
                cell: Some((cell.q, cell.r)),
                ..Fields::default()
            },
        }
    }
}

/// The fields of a decision: `action`, plus `cell` for `Move`, `island` for `Moor`,
/// `other_ship` for `Bombard`.
fn action_fields(action: &Action) -> Fields {
    let mut fields = Fields {
        action: Some(action_name(action)),
        ..Fields::default()
    };
    match action {
        Action::Move { to } => fields.cell = Some((to.q, to.r)),
        Action::Moor { island } => fields.island = Some(island.0),
        Action::Bombard { target } => fields.other_ship = Some(target.0),
        _ => {}
    }
    fields
}

/// The name of an action, for the `action` field of the log (for example `"Moor"`).
/// `Action` is `#[non_exhaustive]`: a new variant is `"Unknown"`.
#[must_use]
pub fn action_name(action: &Action) -> &'static str {
    match action {
        Action::Move { .. } => "Move",
        Action::Moor { .. } => "Moor",
        Action::AskClue => "AskClue",
        Action::Bombard { .. } => "Bombard",
        Action::ProposeAlliance { .. } => "ProposeAlliance",
        Action::AcceptAlliance { .. } => "AcceptAlliance",
        Action::BreakAlliance => "BreakAlliance",
        Action::Declare => "Declare",
        Action::Hold => "Hold",
        _ => "Unknown",
    }
}

/// The name of a rejection, for the `rejection` field of the log (for example
/// `"NotMoored"`).
///
/// A complete `match` without `_`: `Rejection` is not `#[non_exhaustive]`, so if the WG
/// adds a rejection the compiler tells us.
#[must_use]
pub fn rejection_name(rejection: &Rejection) -> &'static str {
    match rejection {
        Rejection::NotANeighbour => "NotANeighbour",
        Rejection::OutsideArchipelago => "OutsideArchipelago",
        Rejection::CellIsLand => "CellIsLand",
        Rejection::CellOccupied => "CellOccupied",
        Rejection::AgainstTheWind => "AgainstTheWind",
        Rejection::NotMoored => "NotMoored",
        Rejection::OutOfRange => "OutOfRange",
        Rejection::NotVisible => "NotVisible",
        Rejection::AlreadyAllied { .. } => "AlreadyAllied",
        Rejection::NotAllied => "NotAllied",
        Rejection::TargetHasSunk => "TargetHasSunk",
        Rejection::NoBerth => "NoBerth",
        Rejection::NoSuchProposal => "NoSuchProposal",
        Rejection::IslandRefused => "IslandRefused",
        Rejection::MailRefused => "MailRefused",
        Rejection::RoundError => "RoundError",
    }
}

/// The name of an island answer, for the `response` field of the log (for example
/// `"Wait"`). `IslandResponse` is `#[non_exhaustive]`: a new variant is `"Unknown"`.
#[must_use]
pub fn response_name(response: &IslandResponse) -> &'static str {
    match response {
        IslandResponse::Respond(_) => "Respond",
        IslandResponse::Refused => "Refused",
        IslandResponse::Wait(_) => "Wait",
        IslandResponse::NothingMore => "NothingMore",
        _ => "Unknown",
    }
}
