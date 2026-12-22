//! # Granny - Tommaso Cattelan
//!
//! Granny tells you her Clue with a long story.
//! Ask early and you get a vague hint and the longer you listen  the better
//! it gets. If you leave, she remembers where she left telling yout he story and goes on from there next time.
//! She also fixes your hull while you visit her.
#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

use std::collections::{BTreeMap, BTreeSet};

use common::geometry::Cell;
use common::islandtrait::island::{
    Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse, RepairHullResponse,
};
use common::islandtrait::types::{Clue, Round, ShipId};

/// granny can have all the ships on her island
const BERTHS: usize = 6;

const STORY_LENGTH: u32 = 20;

/// The Granny Island.
pub struct Granny {
    /// clue form the chart ( full strength )
    clue: Clue,
    /// rounds that a ship has to wait
    wait: u32,
    /// radius of the sea, needed to weaken the clue
    radius: u32,
    /// ships on the berth
    moored: BTreeMap<ShipId, u32>,
    /// ships that left before the end of the story, with the rounds they still have to wait
    paused: BTreeMap<ShipId, u32>,
    /// ships that already have the clue
    served: BTreeSet<ShipId>,
    /// current round of the game
    round: Round,
    /// last round in which granny fixed each ship
    repaired: BTreeMap<ShipId, Round>,
}

impl Granny {
    /// vague hint (clue weakened)
    fn hint(&self, left: u32) -> IslandResponse {
        // a nearer clue is weakened in its own way, with a check
        if let Clue::Nearer { .. } = self.clue {
            return self.nearer_hint(left);
        }
        match self.clue.weaken(self.radius, left) {
            Ok(vague) => IslandResponse::Respond(vague),
            // no hint this round, but there could be one next round
            Err(_) => IslandResponse::Wait(1),
        }
    }

    /// a vague nearer clue
    fn nearer_hint(&self, left: u32) -> IslandResponse {
        // move `b` away from `a` (+1 because with 1 round left it would multiply the distance
        // by 1 and give back the full clue, so plus one makes it multiply by 2 instead)
        let times = left + 1;

        if let Ok(vague) = self.clue.weaken(self.radius, times) {
            // give the hint only if it still contains the real clue
            if self.contains_real_clue(vague) {
                return IslandResponse::Respond(vague);
            }
        }
        // (one round, because next round there could be a hint)
        IslandResponse::Wait(1)
    }

    /// true if every cell of the sea where the real clue holds is also allowed by the `vague` clue
    fn contains_real_clue(&self, vague: Clue) -> bool {
        let centre = Cell { q: 0, r: 0 };
        for cell in centre.disc(self.radius) {
            if self.clue.holds(cell) && !vague.holds(cell) {
                return false;
            }
        }
        true
    }

    /// true if granny hasn't fixed this ship in the last `wait` rounds
    fn can_repair(&self, ship: ShipId) -> bool {
        // she never fixed this ship then she can reapair it
        let Some(&last) = self.repaired.get(&ship) else {
            return true;
        };
        // if she fixed it before then she will repair it only if enough rounds have already passed
        self.round - last >= self.wait
    }
}

impl Island for Granny {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            // adapting the story lenght to the number of rounds of the game
            wait: (init.params.round_cap / STORY_LENGTH).max(1),
            radius: init.params.archipelago_radius,
            moored: BTreeMap::new(),
            paused: BTreeMap::new(),
            served: BTreeSet::new(),
            round: 1,
            repaired: BTreeMap::new(),
        }
    }

    fn moor(&mut self, ship: ShipId) {
        // if the ship is already moored the wait doesn't start again
        if self.moored.contains_key(&ship) {
            return;
        }
        // if the ship has already been here the story goes on from where it stopped
        let left = self.paused.remove(&ship).unwrap_or(self.wait);
        self.moored.insert(ship, left);
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        // if all the berths are taken and the ship is not already moored there is no berth
        if self.moored.len() >= BERTHS && !self.moored.contains_key(&ship) {
            return MoorResponse::NoBerth;
        }
        MoorResponse::Accepted
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.moored.contains_key(&ship)
    }

    fn leave_berth(&mut self, ship: ShipId) {
        // granny remembers where she stopped telling the story
        if let Some(left) = self.moored.remove(&ship) {
            self.paused.insert(ship, left);
        }
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        // if the clue has been already given in full to the ship
        if self.served.contains(&ship) {
            return IslandResponse::NothingMore;
        }
        if let Some(&left) = self.moored.get(&ship) {
            if left > 0 {
                return self.hint(left);
            }
        } else {
            return IslandResponse::Refused;
        }

        // if the remaning wait is zero then granny gives the clue to the ship
        self.served.insert(ship);
        IslandResponse::Respond(self.clue)
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        if self.served.contains(&ship) {
            return None;
        }
        // if the ship is moored the rounds it still has to wait
        if let Some(left) = self.moored.get(&ship) {
            return Some(*left);
        }
        // if the ship isn't moored the rest of the story, or the full story if it never came
        Some(self.paused.get(&ship).copied().unwrap_or(self.wait))
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.served.contains(&ship)
    }

    fn round_advance(&mut self, round: Round) {
        self.round = round;
        for left in self.moored.values_mut() {
            *left = left.saturating_sub(1);
        }
    }

    fn repair_hull(&mut self, ship: ShipId) -> RepairHullResponse {
        // granny fixes every ship that visits her, at most once every `wait` rounds
        if !self.can_repair(ship) {
            return OptionalServiceResponse::Refused;
        }
        self.repaired.insert(ship, self.round);
        OptionalServiceResponse::Accepted(1)
    }
}

#[cfg(test)]
mod tests;
