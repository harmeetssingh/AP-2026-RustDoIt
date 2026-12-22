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

use common::islandtrait::island::{
    HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse,
};
use common::islandtrait::types::{Clue, Round, ShipId};

const WAIT_LENGTH: u32 = 32;

/// rounds of the game divided by this gives the extra wait for every anger level
const ANGER_WAIT_LENGTH: u32 = 50;

/// rounds of the game divided by this gives how long the ban lasts
const BAN_LENGTH: u32 = 50;

/// rounds of the game divided by this gives every how many rounds she goes down one anger level
const FADE_LENGTH: u32 = 4;

/// her anger with a ship has 3 levels at most, so the wait always has a limit.
/// every walkout raises the level by one
/// at any level above 0 she doesn't tell the gossip, and every `fade` rounds she goes down one level
const ANGER_LEVELS: u32 = 3;

/// The Mother-in-law Island.
pub struct MotherInLaw {
    /// clue from the chart (full strength)
    clue: Clue,
    /// radius of the sea, needed to weaken the clue
    radius: u32,
    /// rounds that a ship has to wait
    wait: u32,
    /// rounds added to the wait for every anger level
    anger_wait: u32,
    /// rounds she doesn't let a ship moor after a walkout
    ban_length: u32,
    /// every how many rounds she goes down one anger level
    fade: u32,
    /// current round of the game
    round: Round,
    /// ships moored here, with the rounds they still have to wait
    /// (only one can be waiting at a time the others already finished)
    moored: BTreeMap<ShipId, u32>,
    /// ships that already have the clue
    served: BTreeSet<ShipId>,
    /// anger level with each ship
    anger: BTreeMap<ShipId, u32>,
    /// banned ships, with the round the ban ends
    banned: BTreeMap<ShipId, Round>,
    /// rounds in which every ship moored here
    visits: BTreeMap<ShipId, Vec<Round>>,
}

impl MotherInLaw {
    /// anger level with this ship (0 if she isn't angry)
    fn anger_with(&self, ship: ShipId) -> u32 {
        if let Some(&anger) = self.anger.get(&ship) {
            return anger;
        }
        0
    }

    /// the wait of a new visit: longer if she is angry with the ship
    fn wait_for(&self, ship: ShipId) -> u32 {
        self.wait + self.anger_with(ship) * self.anger_wait
    }

    /// rounds left before the ban of the ship ends (0 if not banned)
    fn ban_left(&self, ship: ShipId) -> u32 {
        // if the ship is banned and the ban isn't over yet
        if let Some(&end) = self.banned.get(&ship)
            && end > self.round
        {
            return end - self.round;
        }
        0
    }
}

impl Island for MotherInLaw {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            radius: init.params.archipelago_radius,
            // adapting everything to the number of rounds of the game ( at least 1)
            wait: (init.params.round_cap / WAIT_LENGTH).max(1),
            anger_wait: (init.params.round_cap / ANGER_WAIT_LENGTH).max(1),
            ban_length: (init.params.round_cap / BAN_LENGTH).max(1),
            fade: (init.params.round_cap / FADE_LENGTH).max(1),
            round: 1,
            moored: BTreeMap::new(),
            served: BTreeSet::new(),
            anger: BTreeMap::new(),
            banned: BTreeMap::new(),
            visits: BTreeMap::new(),
        }
    }

    fn moor(&mut self, ship: ShipId) {
        // if the ship is already moored the wait doesn't start again
        if self.moored.contains_key(&ship) {
            return;
        }
        // she remembers the visit for the gossip
        if let Some(rounds) = self.visits.get_mut(&ship) {
            rounds.push(self.round);
        } else {
            self.visits.insert(ship, vec![self.round]);
        }
        // if the ship already has the clue it only came for the gossip, so it doesn't wait
        if self.served.contains(&ship) {
            self.moored.insert(ship, 0);
        } else {
            self.moored.insert(ship, self.wait_for(ship));
        }
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        // if the ship is already moored it keeps its berth
        if self.moored.contains_key(&ship) {
            return MoorResponse::Accepted;
        }
        // if the ship is banned she doesn't let it in
        if self.ban_left(ship) > 0 {
            return MoorResponse::Refused;
        }
        // a ship that already has the clue only comes for the gossip, so it doesn't wait
        if self.served.contains(&ship) {
            return MoorResponse::Accepted;
        }
        // she talks to one ship at a time: if another ship is still waiting there is no berth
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
        // if the ship leaves before she has finished talking she gets angry
        if let Some(&left) = self.moored.get(&ship)
            && left > 0
        {
            let anger = (self.anger_with(ship) + 1).min(ANGER_LEVELS);
            self.anger.insert(ship, anger);
            // she doesn't let the ship moor for a few rounds
            self.banned.insert(ship, self.round + self.ban_length);
        }
        self.moored.remove(&ship);
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        // if the clue has already been given in full to the ship
        if self.served.contains(&ship) {
            return IslandResponse::NothingMore;
        }
        // if the ship isn't moored she doesn't talk
        let Some(&left) = self.moored.get(&ship) else {
            return IslandResponse::Refused;
        };
        // if she has finished talking she gives the clue to the ship
        if left == 0 {
            self.served.insert(ship);
            return IslandResponse::Respond(self.clue);
        }

        // in the first part of the wait she is still talking about other things:
        // the ship waits until the last part, when the vague clue comes
        // (a nearer clue has no vague clue, so the ship waits for the full one)
        if left > self.wait / 2 && !matches!(self.clue, Clue::Nearer { .. }) {
            return IslandResponse::Wait(left - self.wait / 2);
        }

        // in the last part of the wait she gets to the point and gives a vague clue
        if left <= self.wait / 2
            // (if the clue is a nearer one then the ship just waits)
            && !matches!(self.clue, Clue::Nearer { .. })
            && let Ok(vague) = self.clue.weaken(self.radius, left)
        {
            return IslandResponse::Respond(vague);
        }
        // otherwise the ship has to wait
        IslandResponse::Wait(left)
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
        // if the ship isn't moored it first waits for her to finish with the current ship
        // (or for its ban to end), then the full wait of a new visit
        let mut busy = self.ban_left(ship);
        for &left in self.moored.values() {
            if left > busy {
                busy = left;
            }
        }
        Some(busy + self.wait_for(ship))
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.served.contains(&ship)
    }

    fn ask_history(&mut self, requester: ShipId) -> HistoryResponse {
        // if she is angry with the ship she doesn't tell anything
        if self.anger_with(requester) > 0 {
            return OptionalServiceResponse::Refused;
        }
        // otherwise she tells it who else moored here and when
        let mut gossip = self.visits.clone();
        gossip.remove(&requester);
        OptionalServiceResponse::Accepted(gossip)
    }

    fn round_advance(&mut self, round: Round) {
        self.round = round;
        // every moored ship waits one round less
        for left in self.moored.values_mut() {
            *left = left.saturating_sub(1);
        }
        // every `fade` rounds she goes down one anger level with every ship
        if round.is_multiple_of(self.fade) {
            for anger in self.anger.values_mut() {
                *anger = anger.saturating_sub(1);
            }
        }
    }
}

#[cfg(test)]
mod tests;
