//! Island 2 implementation
//!
//! Island with only 1 mooring spot:
//! - Never weakens the clue: always delivers the original clue at full strength.
//! - Requires a base wait time of 4 rounds (`+3` for each early departure, up to a maximum of `+6`).
//! - Repairs the ship's hull (`repair_hull`): grants `+1` HP while moored, provided that at least
//!   `REPAIR_INTERVAL` (2) rounds have passed since the last repair performed on that ship.
//! - Denies mooring to any ship that has already obtained the complete clue (`NothingMore`).
#![forbid(unsafe_code)]
#![warn(clippy::pedantic)]

use std::collections::BTreeMap;

use common::islandtrait::island::{
    Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse, RepairHullResponse,
};
use common::islandtrait::types::{Clue, Round, ShipId};

///waiting round for the clue
const BASE_WAIT: u32 = 4;
///interval of round for the ship repair
const REPAIR_INTERVAL: u32 = 2;

///Ship History
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ShipHistory {
    ///total moorings
    visits: u32,
    ///total of early departures
    early_departures: u32,
    ///current wait
    current_wait: u32,
    ///received the clue
    received_full: bool,
    ///last repair round
    last_repair_round: Option<Round>,
}

///Island Drydock
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drydock {
    ///clue
    clue: Clue,
    ///round
    round: Round,
    ///moored ship
    moored: Option<ShipId>,
    ///ship historys
    history: BTreeMap<ShipId, ShipHistory>,
}

impl Drydock {
    ///Waiting for the clue
    fn required_wait_for(h: &ShipHistory) -> u32 {
        let desertion_penalty = h.early_departures.min(2).saturating_mul(3);
        BASE_WAIT.saturating_add(desertion_penalty)
    }

    ///true if ship can be repair
    fn can_repair(&self, ship: ShipId) -> bool {
        match self.history.get(&ship) {
            Some(h) => match h.last_repair_round {
                Some(last) => self.round.saturating_sub(last) >= REPAIR_INTERVAL,
                None => true,
            },
            None => true,
        }
    }
}

impl Island for Drydock {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            round: 1,
            moored: None,
            history: BTreeMap::new(),
        }
    }

    fn moor(&mut self, ship: ShipId) {
        if self.can_moor(ship) != MoorResponse::Accepted {
            return;
        }
        self.moored = Some(ship);
        let entry = self.history.entry(ship).or_default();
        entry.visits = entry.visits.saturating_add(1);
        entry.current_wait = 0;
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        if self.moored == Some(ship) {
            return MoorResponse::Refused;
        }

        if let Some(h) = self.history.get(&ship)
            && h.received_full
        {
            return MoorResponse::Refused;
        }

        if self.moored.is_some() {
            return MoorResponse::NoBerth;
        }

        MoorResponse::Accepted
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.moored == Some(ship)
    }

    fn leave_berth(&mut self, ship: ShipId) {
        if self.moored != Some(ship) {
            return;
        }

        self.moored = None;
        let required = self.history.get(&ship).map_or(BASE_WAIT, Self::required_wait_for);

        if let Some(entry) = self.history.get_mut(&ship) {
            let early = entry.current_wait < required && !entry.received_full;
            if early {
                entry.early_departures = entry.early_departures.saturating_add(1);
            }
            entry.current_wait = 0;
        }
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        if self.moored != Some(ship) {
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

        let Some(entry) = self.history.get_mut(&ship) else {
            return IslandResponse::Refused;
        };

        entry.received_full = true;
        IslandResponse::Respond(self.clue)
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        if self.moored != Some(ship) {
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
        if let Some(ship) = self.moored
            && let Some(entry) = self.history.get_mut(&ship)
        {
            entry.current_wait = entry.current_wait.saturating_add(1);
        }
    }

    fn repair_hull(&mut self, ship: ShipId) -> RepairHullResponse {
        if !self.can_repair(ship) {
            return OptionalServiceResponse::Refused;
        }

        let entry = self.history.entry(ship).or_default();
        entry.last_repair_round = Some(self.round);
        OptionalServiceResponse::Accepted(1)
    }
}

#[cfg(test)]
mod tests;
