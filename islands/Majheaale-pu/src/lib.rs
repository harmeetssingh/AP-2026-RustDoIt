//! PU changes her mood every round, and her mood decides how long a Ship
//! waits for its Clue. Her Clue is vague at first and becomes sharper with
//! time, but she gives only one Clue per visit and does not like Ships that
//! come back too soon. She rewards faithful customers.
//!
//! Rules of the house:
//! - **Berths**: [`BERTHS`] Ships at a time; when they are full the answer is
//!   [`MoorResponse::NoBerth`].
//! - **Mood**: at every [`Island::round_advance`] PU draws a [`Mood`] from her
//!   seed. The mood fixes the wait of *new* requests only: a wait, once
//!   announced, never changes (Protocol, "What the Admiralty may rely on").
//! - **Back too soon**: when a Ship leaves, PU draws a pause of
//!   [`MIN_PAUSE`]`..=`[`MAX_PAUSE`] rounds; a Ship that tries to moor before
//!   the pause is over gets [`MoorResponse::Refused`].
//! - **Clue that improves with time**: a Ship's first Clue is weakened by
//!   [`START_LEVEL`] levels (one level is `max(1, radius / 6)`); one level is
//!   dropped every [`ROUNDS_PER_LEVEL`] rounds counted from that Ship's first
//!   visit, down to the original. The level is read when the Clue is handed
//!   over, so waiting longer never makes it worse.
//! - **Random waits**: every request costs a wait while moored, drawn from the
//!   current mood (see [`Mood::wait_range`]). While waiting the Ship gets
//!   [`IslandResponse::Wait`] with the rounds still to wait.
//! - **Start again**: a Ship that leaves during its wait loses it (this is
//!   also the Protocol's rule).
//! - **One Clue per visit**: after a Clue the Ship gets
//!   [`IslandResponse::Refused`] until it leaves and comes back; after the
//!   original it gets [`IslandResponse::NothingMore`].
//! - **Repairs for faithful customers**: [`REPAIR_POINTS`] hull point once
//!   per visit for Ships with at least [`REPAIR_VISITS`] visits; the others,
//!   and a second request in the same visit, are refused.
//! - **History for devoted customers**: Ships with at least
//!   [`HISTORY_VISITS`] visits see every visit of their rivals; the others are
//!   refused. Every disclosed visit is true.
//!
//! Every Ship that keeps coming back and waits as asked gets
//! the original Clue: the level reaches 0 at most
//! `START_LEVEL × ROUNDS_PER_LEVEL` rounds after its first visit. Every
//! weakened Clue has the variant of the original and holds on every cell of
//! the archipelago where the original holds. All randomness comes from
//! [`IslandInit::seed`].

use std::collections::{BTreeMap, BTreeSet};

use common::geometry::Cell;
use common::islandtrait::island::{
    HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse, RepairHullResponse,
};
use common::islandtrait::types::{Clue, Round, ShipId};

/// Display name of this Island, with the group name.
pub const NAME: &str = "Rust Do It · PU";

/// Number of Ships that can be moored at the same time.
pub const BERTHS: usize = 2;

/// Weakening levels of a Ship's first Clue.
pub const START_LEVEL: u32 = 3;

/// Rounds after which the Clue loses one weakening level.
pub const ROUNDS_PER_LEVEL: u32 = 5;

/// Shortest pause, in rounds, before a Ship that left may moor again.
pub const MIN_PAUSE: u32 = 2;

/// Longest pause, in rounds, before a Ship that left may moor again.
pub const MAX_PAUSE: u32 = 4;

/// Visits needed for a hull repair.
pub const REPAIR_VISITS: usize = 3;

/// Hull points given by one repair (the Chart caps the hull).
pub const REPAIR_POINTS: u32 = 1;

/// Visits needed to see the rivals' history.
pub const HISTORY_VISITS: usize = 5;

/// Mixed into the seed, so PU's numbers differ from other users of the same seed.
const SEED_TAG: u64 = u64::from_be_bytes(*b"PU-MOODY");

/// PU's mood in the current round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    /// Short waits.
    Good,
    /// Average waits.
    Normal,
    /// Long waits.
    Grumpy,
}

impl Mood {
    /// The shortest and longest wait, in rounds, of a request made in this mood.
    /// Both are at least 1.
    #[must_use]
    pub const fn wait_range(self) -> (u32, u32) {
        match self {
            Mood::Good => (1, 1),
            Mood::Normal => (1, 2),
            Mood::Grumpy => (2, 3),
        }
    }
}

/*SplitMix64: public constants, no crate and no version drift, and the same
sequence for the same seed on every machine.*/
/// PU's own random numbers, from her seed.
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `lo..=hi` (`lo` if `hi < lo`).
    fn between(&mut self, lo: u32, hi: u32) -> u32 {
        let span = u64::from(hi.saturating_sub(lo)) + 1;
        // `next() % span < span <= u32::MAX + 1`, so the sum fits in `u32`.
        lo.saturating_add(u32::try_from(self.next() % span).unwrap_or(0))
    }

    fn mood(&mut self) -> Mood {
        match self.next() % 3 {
            0 => Mood::Good,
            1 => Mood::Normal,
            _ => Mood::Grumpy,
        }
    }
}

/// What PU remembers about one Ship.
#[derive(Debug, Clone)]
struct Visitor {
    /// Round of the first visit, the start of "time" for the Clue.
    first_visit: Round,
    /// Rounds in which the Ship moored here, ascending.
    visits: Vec<Round>,
    /// Rounds still to wait for the Clue, once announced.
    waiting: Option<u32>,
    /// A Clue was already handed over in the current visit.
    served_this_visit: bool,
    /// The hull was already repaired in the current visit.
    repaired_this_visit: bool,
    /// The Ship holds the original Clue.
    full: bool,
    /// First round in which the Ship may moor again.
    back_from: Round,
}

/// The PU Island. See the crate documentation for its rules.
#[derive(Debug, Clone)]
pub struct Pu {
    clue: Clue,
    radius: u32,
    step: u32,
    round: Round,
    mood: Mood,
    rng: Rng,
    moored: BTreeSet<ShipId>,
    ships: BTreeMap<ShipId, Visitor>,
}

impl Pu {
    /// PU's mood in the current round.
    #[must_use]
    pub fn mood(&self) -> Mood {
        self.mood
    }

    /// Number of times `ship` moored here.
    #[must_use]
    pub fn visits(&self, ship: ShipId) -> usize {
        self.ships.get(&ship).map_or(0, |v| v.visits.len())
    }

    /// Weakening level `ship` would get now: [`START_LEVEL`] at its first
    /// visit, one less every [`ROUNDS_PER_LEVEL`] rounds, never below 0.
    #[must_use]
    pub fn level(&self, ship: ShipId) -> u32 {
        let since = self
            .ships
            .get(&ship)
            .map_or(0, |v| self.round.saturating_sub(v.first_visit));
        START_LEVEL.saturating_sub(since / ROUNDS_PER_LEVEL)
    }

    /// Whether every cell of the archipelago where the original holds also satisfies `vague`.
    fn contains_original(&self, vague: Clue) -> bool {
        Cell { q: 0, r: 0 }
            .disc(self.radius)
            .all(|cell| !self.clue.holds(cell) || vague.holds(cell))
    }

    /*The Clue weakened by `level`. `Nearer` is weakened by moving `b` away
    from `a` by a factor (`times < 2` gives the original back), the other
    variants by `level × step`. If a weakening fails or would not contain
    the original (a `Nearer` near the edge of the map), a smaller one is
    tried; at worst the original is given, which is always valid.*/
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

impl Island for Pu {
    fn new(init: IslandInit) -> Self {
        let mut rng = Rng(init.seed ^ SEED_TAG);
        let mood = rng.mood();
        Self {
            clue: init.clue,
            radius: init.params.archipelago_radius,
            step: (init.params.archipelago_radius / 6).max(1),
            round: 1,
            mood,
            rng,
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
        let round = self.round;
        let v = self.ships.entry(ship).or_insert_with(|| Visitor {
            first_visit: round,
            visits: Vec::new(),
            waiting: None,
            served_this_visit: false,
            repaired_this_visit: false,
            full: false,
            back_from: round,
        });
        v.visits.push(round);
        v.waiting = None;
        v.served_this_visit = false;
        v.repaired_this_visit = false;
    }

    /*Read-only: the pause was drawn when the Ship left, so no
    randomness here. A Ship already moored is always accepted.*/
    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        if self.moored.contains(&ship) {
            return MoorResponse::Accepted;
        }
        if self.ships.get(&ship).is_some_and(|v| self.round < v.back_from) {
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

    // The wait is lost and PU draws how long the Ship must stay away.
    fn leave_berth(&mut self, ship: ShipId) {
        if !self.moored.remove(&ship) {
            return;
        }
        let pause = self.rng.between(MIN_PAUSE, MAX_PAUSE);
        if let Some(v) = self.ships.get_mut(&ship) {
            v.waiting = None;
            v.served_this_visit = false;
            v.back_from = self.round.saturating_add(pause);
        }
    }

    /*No wait yet => one is drawn from the mood of this round (`Wait(n)`);
    still waiting => the rounds left, which only `round_advance` lowers, so an
    announced wait never changes; wait over => the Clue for the
    level of this round. One Clue per visit: then `Refused` until the Ship
    leaves and comes back.*/
    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        if !self.moored.contains(&ship) {
            return IslandResponse::Refused;
        }
        let mood = self.mood;
        let level = self.level(ship);
        let Some(v) = self.ships.get(&ship) else {
            return IslandResponse::Refused;
        };
        if v.full {
            return IslandResponse::NothingMore;
        }
        if v.served_this_visit {
            return IslandResponse::Refused;
        }
        match v.waiting {
            Some(0) => {
                let clue = self.clue_at(level);
                let full = clue == self.clue;
                if let Some(v) = self.ships.get_mut(&ship) {
                    v.waiting = None;
                    v.served_this_visit = true;
                    v.full = full;
                }
                IslandResponse::Respond(clue)
            }
            Some(n) => IslandResponse::Wait(n),
            None => {
                let (lo, hi) = mood.wait_range();
                let n = self.rng.between(lo, hi);
                if let Some(v) = self.ships.get_mut(&ship) {
                    v.waiting = Some(n);
                }
                IslandResponse::Wait(n)
            }
        }
    }

    // `None` when not moored or nothing asked; `Some(0)`: ask now.
    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        if !self.moored.contains(&ship) {
            return None;
        }
        self.ships.get(&ship).and_then(|v| v.waiting)
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.ships.get(&ship).is_some_and(|v| v.full)
    }

    // Moored Ships have waited one round more; then the new mood.
    fn round_advance(&mut self, round: Round) {
        self.round = round;
        for ship in &self.moored {
            if let Some(v) = self.ships.get_mut(ship)
                && let Some(n) = v.waiting.as_mut()
            {
                *n = n.saturating_sub(1);
            }
        }
        self.mood = self.rng.mood();
    }

    /*Once per visit. The flag gives the same result
    with both Charts: without it a faithful Ship that stays moored would be
    repaired every round.*/
    fn repair_hull(&mut self, ship: ShipId) -> RepairHullResponse {
        let faithful = self.visits(ship) >= REPAIR_VISITS;
        match self.ships.get_mut(&ship) {
            Some(v) if faithful && !v.repaired_this_visit && self.moored.contains(&ship) => {
                v.repaired_this_visit = true;
                OptionalServiceResponse::Accepted(REPAIR_POINTS)
            }
            _ => OptionalServiceResponse::Refused,
        }
    }

    /*Only true visits, in ascending order (rounds only grow), never the
    requester's own; Ships that never moored have no entry (WG contract).*/
    fn ask_history(&mut self, requester: ShipId) -> HistoryResponse {
        if self.visits(requester) < HISTORY_VISITS {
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
