//! Huss is the opposite of [PU](crate::pu): no mood and no chance, only
//! office rules. Every request is a *dossier* that takes exactly
//! [`WAIT`] rounds; every closed dossier makes the next Clue sharper. She has
//! a single berth and keeps office hours.
//!
//! Rules of the house:
//! - **Berths**: [`BERTHS`] Ship at a time; when it is taken the answer is
//!   [`MoorResponse::NoBerth`].
//! - **Office hours**: the office is closed in every round that is a multiple
//!   of [`CLOSED_EVERY`]. A closed office refuses new moorings
//!   ([`MoorResponse::Refused`]) but never sends away a Ship already moored,
//!   and its dossiers keep going.
//! - **Nothing to collect**: a Ship that already holds the original Clue is
//!   refused at the mooring.
//! - **Fixed wait**: every request costs exactly [`WAIT`] rounds while moored.
//!   While waiting the Ship gets [`IslandResponse::Wait`] with the rounds still
//!   to wait.
//! - **Clue that improves at every dossier**: a Ship's first Clue is weakened
//!   by [`START_LEVEL`] levels (one level is `max(1, radius / 6)`); every
//!   closed dossier drops one level, down to the original.
//! - **Several dossiers per visit**: after a Clue the Ship may ask again at
//!   once; a new dossier starts with a new wait of [`WAIT`] rounds. After the
//!   original it gets [`IslandResponse::NothingMore`].
//! - **Start again**: a Ship that leaves during its wait loses that dossier
//!   (the Protocol's rule); the dossiers already closed stay closed.
//! - **Repairs after a dossier**: every closed dossier earns
//!   [`REPAIR_POINTS`] hull point, collected at the next mooring (the WG
//!   Chart offers repairs only right after a mooring). Without a dossier to
//!   collect the repair is refused.
//! - **History for the last step**: a Ship with at least [`START_LEVEL`]
//!   closed dossiers (its next Clue is the original) sees every visit of its
//!   rivals; the others are refused. Every disclosed visit is true.
//! - **No chance**: [`IslandInit::seed`] is not used. The same calls always
//!   give the same answers, whatever the seed.
//!
//! Every Ship that keeps coming back and waits as asked gets
//! the original Clue after `START_LEVEL + 1` dossiers. Every weakened Clue has
//! the variant of the original and holds on every cell of the archipelago
//! where the original holds.

use std::collections::{BTreeMap, BTreeSet};

use common::geometry::Cell;
use common::islandtrait::island::{
    HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse, RepairHullResponse,
};
use common::islandtrait::types::{Clue, Round, ShipId};

/// Display name of this Island, with the group name.
pub const NAME: &str = "Rust Do It · Huss";

/// Number of Ships that can be moored at the same time.
pub const BERTHS: usize = 1;

/// The office is closed in every round that is a multiple of this number.
pub const CLOSED_EVERY: Round = 4;

/// Rounds every dossier takes.
pub const WAIT: u32 = 2;

/// Weakening levels of a Ship's first Clue.
pub const START_LEVEL: u32 = 3;

/// Hull points given for one closed dossier (the Chart caps the hull).
pub const REPAIR_POINTS: u32 = 1;

/// What Huss remembers about one Ship.
#[derive(Debug, Clone, Default)]
struct Visitor {
    /// Rounds in which the Ship moored here, ascending.
    visits: Vec<Round>,
    /// Rounds still to wait for the open dossier, if there is one.
    waiting: Option<u32>,
    /// Dossiers closed so far, each one with a Clue handed over.
    closed: u32,
    /// Closed dossiers whose repair was not collected yet.
    repairs_due: u32,
    /// The Ship holds the original Clue.
    full: bool,
}

/// The Huss Island. See the module documentation for its rules.
#[derive(Debug, Clone)]
pub struct Huss {
    clue: Clue,
    radius: u32,
    step: u32,
    round: Round,
    moored: BTreeSet<ShipId>,
    ships: BTreeMap<ShipId, Visitor>,
}

impl Huss {
    /// Whether the office is closed in the current round.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        is_closed_in(self.round)
    }

    /// Number of times `ship` moored here.
    #[must_use]
    pub fn visits(&self, ship: ShipId) -> usize {
        self.ships.get(&ship).map_or(0, |v| v.visits.len())
    }

    /// Number of dossiers `ship` has closed (Clues received).
    #[must_use]
    pub fn closed_dossiers(&self, ship: ShipId) -> u32 {
        self.ships.get(&ship).map_or(0, |v| v.closed)
    }

    /// Weakening level of the next Clue for `ship`: [`START_LEVEL`] minus its
    /// closed dossiers, never below 0.
    #[must_use]
    pub fn level(&self, ship: ShipId) -> u32 {
        START_LEVEL.saturating_sub(self.closed_dossiers(ship))
    }

    /// Whether every cell of the archipelago where the original holds also satisfies `vague`.
    fn contains_original(&self, vague: Clue) -> bool {
        Cell { q: 0, r: 0 }
            .disc(self.radius)
            .all(|cell| !self.clue.holds(cell) || vague.holds(cell))
    }

    /*Same weakening as PU: `Nearer` moves `b` away by a factor, the other
    variants by `level × step`; if a weakening fails or would not contain
    the original, a smaller one is tried, at worst the original.*/
    /// The Clue for weakening `level` (the original for level 0).
    fn clue_at(&self, level: u32) -> Clue {
        if level == 0 {
            return self.clue;
        }
        let (most, least) = match self.clue {
            Clue::Nearer { .. } => (level + 1, 2),
            _ => (level.saturating_mul(self.step), 1),
        };
        (least..=most)
            .rev()
            .filter_map(|times| self.clue.weaken(self.radius, times).ok())
            .find(|&vague| self.contains_original(vague))
            .unwrap_or(self.clue)
    }
}

/// Whether the office is closed in `round`.
fn is_closed_in(round: Round) -> bool {
    round.is_multiple_of(CLOSED_EVERY)
}

impl Island for Huss {
    // The seed is not used: Huss has no chance at all.
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            radius: init.params.archipelago_radius,
            step: (init.params.archipelago_radius / 6).max(1),
            round: 1,
            moored: BTreeSet::new(),
            ships: BTreeMap::new(),
        }
    }

    /*Registers the visit. A Ship already moored is left as it is; a Ship
    that `can_moor` would refuse is not registered (Chart precondition broken).*/
    fn moor(&mut self, ship: ShipId) {
        if self.moored.contains(&ship) || self.can_moor(ship) != MoorResponse::Accepted {
            return;
        }
        self.moored.insert(ship);
        let v = self.ships.entry(ship).or_default();
        v.visits.push(self.round);
        v.waiting = None;
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        if self.moored.contains(&ship) {
            return MoorResponse::Accepted;
        }
        if self.ships.get(&ship).is_some_and(|v| v.full) || self.is_closed() {
            return MoorResponse::Refused;
        }
        if self.moored.len() >= BERTHS {
            return MoorResponse::NoBerth;
        }
        MoorResponse::Accepted
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.moored.contains(&ship)
    }

    // The open dossier is lost; the closed ones stay.
    fn leave_berth(&mut self, ship: ShipId) {
        if self.moored.remove(&ship)
            && let Some(v) = self.ships.get_mut(&ship)
        {
            v.waiting = None;
        }
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        if !self.moored.contains(&ship) {
            return IslandResponse::Refused;
        }
        let level = self.level(ship);
        let Some(v) = self.ships.get(&ship) else {
            return IslandResponse::Refused;
        };
        if v.full {
            return IslandResponse::NothingMore;
        }
        match v.waiting {
            Some(0) => {
                let clue = self.clue_at(level);
                let full = clue == self.clue;
                if let Some(v) = self.ships.get_mut(&ship) {
                    v.waiting = None;
                    v.closed = v.closed.saturating_add(1);
                    v.repairs_due = v.repairs_due.saturating_add(1);
                    v.full = full;
                }
                IslandResponse::Respond(clue)
            }
            Some(n) => IslandResponse::Wait(n),
            None => {
                if let Some(v) = self.ships.get_mut(&ship) {
                    v.waiting = Some(WAIT);
                }
                IslandResponse::Wait(WAIT)
            }
        }
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        if !self.moored.contains(&ship) {
            return None;
        }
        self.ships.get(&ship).and_then(|v| v.waiting)
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.ships.get(&ship).is_some_and(|v| v.full)
    }

    // Moored Ships have waited one round more, even when the office is closed.
    fn round_advance(&mut self, round: Round) {
        self.round = round;
        for ship in &self.moored {
            if let Some(v) = self.ships.get_mut(ship)
                && let Some(n) = v.waiting.as_mut()
            {
                *n = n.saturating_sub(1);
            }
        }
    }

    // One collected repair per closed dossier, one per mooring.
    fn repair_hull(&mut self, ship: ShipId) -> RepairHullResponse {
        if !self.moored.contains(&ship) {
            return OptionalServiceResponse::Refused;
        }
        match self.ships.get_mut(&ship) {
            Some(v) if v.repairs_due > 0 => {
                v.repairs_due -= 1;
                OptionalServiceResponse::Accepted(REPAIR_POINTS)
            }
            _ => OptionalServiceResponse::Refused,
        }
    }

    // Only true visits, in ascending order, never the requester's own.
    fn ask_history(&mut self, requester: ShipId) -> HistoryResponse {
        if self.closed_dossiers(requester) < START_LEVEL {
            return OptionalServiceResponse::Refused;
        }
        OptionalServiceResponse::Accepted(
            self.ships
                .iter()
                .filter(|(ship, v)| **ship != requester && !v.visits.is_empty())
                .map(|(ship, v)| (*ship, v.visits.clone()))
                .collect(),
        )
    }
}
