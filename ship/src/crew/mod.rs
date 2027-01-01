//! The crew: each pirate suggests a move, the captain picks one

pub mod captain;
pub mod digger;
pub mod gunner;
pub mod navigator;

use crate::bridge::stopwatch::Stopwatch;
use crate::compute::routes::Arrivals;
use crate::memory::Memory;
use crate::memory::sea_map::Ci;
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
    /// A shot that surely sinks, while we wait at an island
    SureShot,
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
    /// Shooting a rival that sinks with one shot
    SureShot {
        /// Target ship
        target: ShipId,
        /// hull before the shot
        hull: u32,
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
    /// Earliest arrival times from our cell, computed once per round
    pub arrivals: &'a Arrivals,
    /// Round stopwatch
    pub stopwatch: &'a Stopwatch,
}

/// Crew member that inspects state and proposes actions
pub trait Pirate<T: Map> {
    /// Pirate name for the logbook
    fn name(&self) -> &'static str;
    /// Produces zero or more proposals; reads the memory, never changes it
    fn propose(&mut self, mem: &Memory<T>, ctx: &Context<'_>) -> Vec<Proposal>;
}

/// Container holding all pirates
#[derive(Debug, Default)]
pub struct Crew {
    /// Handles islands, mooring, defence and escape
    pub navigator: navigator::Navigator,
    /// Declares and digs
    pub digger: digger::Digger,
    /// Shoots only when the shot surely sinks
    pub gunner: gunner::Gunner,
}

impl Crew {
    /// Collects proposals from every pirate in fixed order
    pub fn propose<T: Map>(&mut self, mem: &Memory<T>, ctx: &Context<'_>) -> Vec<Proposal> {
        let mut all = self.navigator.propose(mem, ctx);
        all.extend(self.digger.propose(mem, ctx));
        all.extend(self.gunner.propose(mem, ctx));
        all
    }
}

/// Next action to go to cell `a`
#[must_use]
pub fn towards<T: Map>(mem: &Memory<T>, arrivals: &Arrivals, a: Ci) -> Option<Action> {
    let step = arrivals.first_step(a)?;
    let range = mem.sea_map.params().bombard_range;

    // a ship blocking the next two cells: shoot it if we can
    for v in arrivals.route_start(a, 2) {
        let Some(cell) = mem.sea_map.cell(v) else {
            continue;
        };
        for &(ship, ship_cell) in &mem.state.visible {
            if ship_cell == cell && mem.state.position.distance(cell) <= range {
                return Some(Action::Bombard { target: ship });
            }
        }
    }

    step.action(&mem.sea_map)
}
