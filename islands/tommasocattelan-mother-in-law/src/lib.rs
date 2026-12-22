//! # Mother-in-law - Tommaso Cattelan
//!
//! Stay until she has finished talking and she gives you the full Clue
//! and she  tells you who else has been there before you, but if u leave early she
//! gets angry so she won't let you moor for a few rounds, the wait is going to be
//! longer, and she stops telling you gossip about who has been there before you.
//! She talks to one Ship at a time

#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

use std::collections::{BTreeMap, BTreeSet};

use common::islandtrait::island::{Island, IslandInit, IslandResponse, MoorResponse};
use common::islandtrait::types::{Clue, Round, ShipId};

const WAIT_LENGTH: u32 = 32;

/// The Mother-in-law Island.
pub struct MotherInLaw {
    /// clue from the chart (full strength)
    clue: Clue,
    /// rounds that a ship has to wait
    wait: u32,
    /// ships moored here, with the rounds they still have to wait
    /// (only one can be waiting at a time the others already finished)
    moored: BTreeMap<ShipId, u32>,
    /// ships that already have the clue
    served: BTreeSet<ShipId>,
}

impl Island for MotherInLaw {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            // adapting the wait to the number of rounds of the game
            wait: (init.params.round_cap / WAIT_LENGTH).max(1),
            moored: BTreeMap::new(),
            served: BTreeSet::new(),
        }
    }

    fn moor(&mut self, ship: ShipId) {
        // if the ship is already moored the wait doesn't start again
        if self.moored.contains_key(&ship) {
            return;
        }
        self.moored.insert(ship, self.wait);
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        // if the ship is already moored it keeps its berth
        if self.moored.contains_key(&ship) {
            return MoorResponse::Accepted;
        }

        // ships that finished their wait can stay moored they don't block anybody
        for left in self.moored.values() {
            if *left > 0 {
                return MoorResponse::NoBerth;
            }
        }
        MoorResponse::Accepted
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.moored.contains_key(&ship)
    }

    fn leave_berth(&mut self, ship: ShipId) {
        self.moored.remove(&ship);
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        // if the clue has already been given in full to the ship
        if self.served.contains(&ship) {
            return IslandResponse::NothingMore;
        }
        if let Some(&left) = self.moored.get(&ship) {
            // if the ship still has to wait
            if left > 0 {
                return IslandResponse::Wait(left);
            }
        } else {
            // if the ship isn't moored she doesn't talk
            return IslandResponse::Refused;
        }

        // if the remaining wait is zero she gives the clue to the ship
        self.served.insert(ship);
        IslandResponse::Respond(self.clue)
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        // if the ship already has the clue there is nothing to wait for
        if self.served.contains(&ship) {
            return None;
        }
        // if the ship is moored the rounds it still has to wait
        if let Some(left) = self.moored.get(&ship) {
            return Some(*left);
        }
        // if the ship isn't moored the remaning wait is the rounds the mother in law is talking with the current ship plus
        // the full wait of a new visit
        let mut busy = 0;
        for &left in self.moored.values() {
            if left > busy {
                busy = left;
            }
        }
        Some(busy.saturating_add(self.wait))
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.served.contains(&ship)
    }

    // param round not used yet
    fn round_advance(&mut self, _round: Round) {
        // every moored ship waits one round less
        for left in self.moored.values_mut() {
            *left = left.saturating_sub(1);
        }
    }
}
