//! The crew: each pirate suggests a move, the captain picks one

pub mod captain;
pub mod digger;
pub mod navigator;

use crate::bridge::stopwatch::Stopwatch;
use common::geometry::Map;
use common::messages::harness_prelude::Action;
use common::shared::{IslandId, Round, ShipId};

/// Priority list of Actions as specified by the adopted strategy
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// Declare the treasure
    Declare,
    /// Leave mooring under fire
    MooringDefence,
    /// Escape after being shot
    Escape,
    /// Sail straight to the only candidate cell
    Sprint,
    /// Try one of the few remaining candidate cells
    Dig,
    /// Handle mooring, clue requests, or waiting at an island
    AtIsland,
    /// Sail toward the next island
    IslandTour,
    /// Fallback Hold
    SafeMove,
}

/// Explanation recorded in the logbook for a proposal
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Only one candidate left and we are standing on it
    TreasureCertain,
    /// Trying one of the last candidate cells
    TryCell {
        /// Remaining candidate cells
        candidates: usize,
    },
    /// Sailing toward the only remaining cell
    ToTreasure {
        /// Estimated rounds
        round: u32,
    },
    /// Sailing toward a cell to declare
    ToDig {
        /// Remaining candidate cells
        candidates: usize,
    },
    /// Casting off because we are under fire
    MooringDefence {
        /// Nearest rival
        rival: ShipId,
    },
    /// Escaping from a shooter
    Escape {
        /// Shooter if known
        from: Option<ShipId>,
    },
    /// Mooring at an island
    Mooring {
        /// Target island
        island: IslandId,
    },
    /// Asking an island for a clue
    AskingClue {
        /// Target island
        island: IslandId,
    },
    /// Confirming whether a clue is at full strength
    Confirm {
        /// Target island
        island: IslandId,
    },
    /// Waiting at an island
    Waiting {
        /// Target island
        island: IslandId,
        /// Rounds left
        left: u32,
    },
    /// Sailing toward an island
    ToIsland {
        /// Target island
        island: IslandId,
        /// Estimated rounds
        round: u32,
    },
    /// Nothing else to do
    Nothing,
}

/// Action proposed by a crew member
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proposal {
    /// Proposed action
    pub action: Action,
    /// Priority rule
    pub rule: Rule,
    /// Estimated rounds to complete
    pub cost: u32,
    /// Reason for the logbook
    pub reason: Reason,
}

impl Proposal {
    /// Safe fallback proposal
    #[must_use]
    pub fn hold() -> Self {
        Self {
            action: Action::Hold,
            rule: Rule::SafeMove,
            cost: u32::MAX,
            reason: Reason::Nothing,
        }
    }
}

/// Shared per-round data passed to crew members
pub struct Context<'a> {
    /// Current round
    pub round: Round,
    /// Round stopwatch
    pub stopwatch: &'a Stopwatch,
    // TODO stub: add `pub arrivals: &'a Arrivals` once compute::routes is implemented
}

/// Crew member that inspects state and proposes actions
pub trait Pirate<T: Map> {
    /// Pirate name for the logbook
    fn name(&self) -> &'static str;
    /// Produces zero or more proposals
    // TODO stub: pass `mem: &Memory<T>` instead of `map: &T` once memory::Memory is ready
    fn propose(&mut self, map: &T, ctx: &Context<'_>) -> Vec<Proposal>;
}

/// Container holding all pirates
#[derive(Debug, Default)]
pub struct Crew {
    /// Handles islands, mooring, defence and escape
    pub navigator: navigator::Navigator,
    // TODO stub: add `pub digger: digger::Digger` once crew::digger is implemented
}

impl Crew {
    /// collects proposals from every pirate in fixed order
    // TODO stub: take `mem: &Memory<T>`
    pub fn propose<T: Map>(&mut self, map: &T, ctx: &Context<'_>) -> Vec<Proposal> {
        // TODO stub: needs sefl.digger
        self.navigator.propose(map, ctx)
    }
}

// TODO stub: add `pub fn towards(...)` once Memory and Arrivals exist
