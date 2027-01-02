//! Implementation Island 1
//! - 2 mooring slots available simultaneously.
//! - First visit: sells a weakened version of the clue at a low cost (2 rounds)
//!   (if it can be safely weakened; otherwise, it provides the full version immediately).
//! - Second visit: sells the original, full-strength clue (5 rounds).
//! - Imposes a penalty of `+2` rounds (up to 2 times) on anyone who leaves the mooring before receiving an answer.
//! - Offers an optional `ask_history` service, providing the mooring durations of rivals.
//! - Denies mooring to anyone who has already obtained the complete clue (`NothingMore`).
#![forbid(unsafe_code)]
#![warn(clippy::pedantic)]

use std::collections::{BTreeMap, BTreeSet};

use common::geometry::Cell;
use common::islandtrait::island::{
    HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse,
};

use common::islandtrait::types::{Clue, Round, ShipId};

///Max berths
const MAX_BERTHS: usize = 2;
///Waiting rounds for weak clue
const WEAK_WAIT: u32 = 2;
///Waiting round for full clue
const FULL_WAIT: u32 = 5;
///Weaken step
const WEAKEN_STEP: u32 = 4;

//Ship History
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ShipHistory {
    ///total moorings
    visits: u32,
    ///total early departures
    early_departures: u32,
    ///current wait in this moor
    current_wait: u32,
    ///already had a weak clue
    received_weak: bool,
    ///already have the full clue
    received_full: bool,
    ///if the ship received the clue in the current moor
    got_answer_this_visit: bool,
    ///rounds of mooring
    moor_rounds: Vec<Round>,
}

///Island Broker
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broker {
    ///Original Clue
    clue: Clue,
    ///Radius of the map
    radius: u32,
    ///Round
    round: Round,
    ///Mooring ships
    moored: BTreeSet<ShipId>,
    ///History of the ships with this island
    history: BTreeMap<ShipId, ShipHistory>,
}

impl Broker {
    ///Waiting round for h
    fn required_wait_for(h: &ShipHistory) -> u32 {
        let desertion_penalty = h.early_departures.min(2).saturating_mul(2);
        let base = if h.received_weak { FULL_WAIT } else { WEAK_WAIT };
        base.saturating_add(desertion_penalty)
    }

    fn weaken_clue(&self, step: u32) -> Option<Clue> {
        if step == 0 {
            return Some(self.clue);
        }

        if let Clue::Nearer { .. } = self.clue {
            let times = step.saturating_add(1);
            if let Ok(vague) = self.clue.weaken(self.radius, times)
                && self.contains_real_clue(vague)
            {
                return Some(vague);
            }
            return None;
        }
        self.clue.weaken(self.radius, step).ok()
    }

    fn contains_real_clue(&self, vague: Clue) -> bool {
        let centre = Cell { q: 0, r: 0 };
        for cell in centre.disc(self.radius) {
            if self.clue.holds(cell) && !vague.holds(cell) {
                return false;
            }
        }
        true
    }
}

impl Island for Broker {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            radius: init.params.archipelago_radius,
            round: 1,
            moored: BTreeSet::new(),
            history: BTreeMap::new(),
        }
    }

    fn moor(&mut self, ship: ShipId) {
        if self.can_moor(ship) != MoorResponse::Accepted {
            return;
        }
        self.moored.insert(ship);
        let entry = self.history.entry(ship).or_default();
        entry.visits = entry.visits.saturating_add(1);
        entry.current_wait = 0;
        entry.got_answer_this_visit = false;
        entry.moor_rounds.push(self.round);
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        if self.moored.contains(&ship) {
            return MoorResponse::Refused;
        }

        if let Some(h) = self.history.get(&ship)
            && h.received_full
        {
            return MoorResponse::Refused;
        }

        if self.moored.len() >= MAX_BERTHS {
            return MoorResponse::NoBerth;
        }
        MoorResponse::Accepted
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.moored.contains(&ship)
    }

    fn leave_berth(&mut self, ship: ShipId) {
        if !self.moored.remove(&ship) {
            return;
        }
        let required = self.history.get(&ship).map_or(WEAK_WAIT, Self::required_wait_for);
        if let Some(entry) = self.history.get_mut(&ship) {
            let early = entry.current_wait < required && !entry.received_full && !entry.got_answer_this_visit;
            if early {
                entry.early_departures = entry.early_departures.saturating_add(1);
            }
            entry.current_wait = 0;
        }
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        if !self.moored.contains(&ship) {
            return IslandResponse::Refused;
        }

        let Some(h) = self.history.get(&ship) else {
            return IslandResponse::Refused;
        };

        if h.received_full {
            return IslandResponse::NothingMore;
        }

        let required = Self::required_wait_for(h);
        if h.current_wait < required {
            return IslandResponse::Wait(required.saturating_sub(h.current_wait));
        }

        let weak_attemp = if h.received_weak {
            None
        } else {
            self.weaken_clue(WEAKEN_STEP).filter(|&weak| weak != self.clue)
        };

        let Some(entry) = self.history.get_mut(&ship) else {
            return IslandResponse::Refused;
        };

        if let Some(weak_clue) = weak_attemp {
            entry.received_weak = true;
            entry.got_answer_this_visit = true;
            entry.current_wait = 0;
            IslandResponse::Respond(weak_clue)
        } else {
            entry.received_full = true;
            entry.got_answer_this_visit = true;
            IslandResponse::Respond(self.clue)
        }
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        if !self.moored.contains(&ship) {
            return None;
        }

        match self.history.get(&ship) {
            Some(h) if !h.received_full => {
                let required = Self::required_wait_for(h);
                Some(required.saturating_sub(h.current_wait))
            }
            _ => None,
        }
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        self.history.get(&ship).is_none_or(|h| !h.received_full)
    }

    fn round_advance(&mut self, round: Round) {
        self.round = round;
        for &ship in &self.moored {
            if let Some(entry) = self.history.get_mut(&ship) {
                entry.current_wait = entry.current_wait.saturating_add(1);
            }
        }
    }

    fn ask_history(&mut self, requester: ShipId) -> HistoryResponse {
        let mut discolsed = BTreeMap::new();
        for (&ship, h) in &self.history {
            if ship != requester && !h.moor_rounds.is_empty() {
                discolsed.insert(ship, h.moor_rounds.clone());
            }
        }
        OptionalServiceResponse::Accepted(discolsed)
    }
}

#[cfg(test)]
mod tests;
