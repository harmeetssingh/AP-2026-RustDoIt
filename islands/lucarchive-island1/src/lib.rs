//! Mesiano Island - Rust Do It / lucarchive
//! Like Mesiano this island is supposed to only be passed through to get to other islands.
//! Concretely: this island gives strong Clues quickly and does the bare minimum on ship repair.
//! Clues Strat: after 3 rounds a rather strong Clue and after other 3 rounds the max Clue.
//! Repair Strat: repairs only 1 hp on the first turn moored of a certain Ship (if hull is maxed then it is wasted)
//! Moor Strat: camping on the island isn't convenient (other Ships can explore and take initiative to attack)

//! # AI usage
//!
//! Parts of this crate were generated with Claude (Anthropic, Claude Opus 5.5).
//! Prompt:
//! Fai la code review di questo codice. Rispondi alle AI Q e genera i casi di test come
//! indicato. Spiegami anche come e cosa fare per dichiarare l'uso dell'AI secondo il
//! documento del prof
//!

#![deny(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::pedantic)]

use std::collections::{BTreeMap, BTreeSet};

use common::clues::Clue;
use common::islandtrait::island::{
    HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse, RepairHullResponse,
};
use common::islandtrait::types::{Round, ShipId};

// only one to create tension if multiple ships in the vicinity want its services
const BERTH_SLOTS: usize = 1;

// waiting time to get the next Clue
const WAIT_TIME: u32 = 3;

// bare-minimum repair
const REPAIR_HP: u32 = 1;

// set amount to weaken the first clue given
const FIRST_ANSWER_WEAKENING: u32 = 2;

/// An Island to be visited only briefly
#[derive(Clone, Debug)]
pub struct MesianoIsland {
    clue: Clue,                            // full-strength clue
    ships: BTreeSet<ShipId>,               // moored ships (generic to accommodate future changes)
    history: BTreeMap<ShipId, Vec<Round>>, // history of visiting ships
    served: BTreeSet<ShipId>,              // ships with full-strength clue
    waited: BTreeMap<ShipId, u32>,         // how much each ship has waited
    repaired: BTreeSet<ShipId>,            // who has been repaired
    weakened_given: BTreeSet<ShipId>,      /* who has been given the weakened clue but not the
                                           full-strength one */
    first_answer: Clue, // same first answer for everyone
    round: Round,       // internal round
}

impl Island for MesianoIsland {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            ships: BTreeSet::new(),
            history: BTreeMap::new(),
            served: BTreeSet::new(),
            waited: BTreeMap::new(),
            repaired: BTreeSet::new(),
            first_answer: weaken_first_answer(init.clue, init.params.archipelago_radius),
            weakened_given: BTreeSet::new(),
            round: 1,
        }
    }

    fn moor(&mut self, ship: ShipId) {
        if self.can_moor(ship) != MoorResponse::Accepted {
            return;
        }
        self.ships.insert(ship);
        self.history.entry(ship).or_default().push(self.round);
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        if self.ships.contains(&ship) {
            MoorResponse::Refused
        } else if self.ships.len() >= BERTH_SLOTS {
            MoorResponse::NoBerth
        } else {
            MoorResponse::Accepted
        }
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.ships.contains(&ship)
    }

    fn leave_berth(&mut self, ship: ShipId) {
        self.ships.remove(&ship);
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        if !self.is_moored(ship) {
            return IslandResponse::Refused;
        }
        if self.served.contains(&ship) {
            return IslandResponse::NothingMore;
        }
        let left = self.rounds_left(ship);
        if left > 0 {
            return IslandResponse::Wait(left);
        }
        if self.weakened_given.contains(&ship) || self.first_answer == self.clue {
            self.weakened_given.remove(&ship);
            self.served.insert(ship);
            IslandResponse::Respond(self.clue)
        } else {
            self.weakened_given.insert(ship);
            self.waited.insert(ship, 0); // the full Clue costs another WAIT_TIME rounds
            IslandResponse::Respond(self.first_answer)
        }
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        // gives rounds_left(ship) if there's stronger Clues to be given
        if self.served.contains(&ship) {
            None
        } else {
            Some(self.rounds_left(ship))
        }
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.served.contains(&ship)
    }

    fn round_advance(&mut self, round: Round) {
        self.round = round; // increases internal round counter
        for &ship in &self.ships {
            if !self.served.contains(&ship) {
                let waited = self.waited.entry(ship).or_insert(0);
                *waited = waited.saturating_add(1);
            }
        }
    }

    fn repair_hull(&mut self, ship: ShipId) -> RepairHullResponse {
        if self.is_moored(ship) && self.repaired.insert(ship) {
            OptionalServiceResponse::Accepted(REPAIR_HP)
        } else {
            OptionalServiceResponse::Refused
        }
    }

    fn ask_history(&mut self, requester: ShipId) -> HistoryResponse {
        if !self.is_moored(requester) {
            return OptionalServiceResponse::Refused;
        }
        let it = self.history.iter();
        let rivals = it
            .filter(|(ship, _)| **ship != requester)
            .map(|(ship, rounds)| (*ship, rounds.clone()))
            .collect();
        OptionalServiceResponse::Accepted(rivals)
    }
}

impl MesianoIsland {
    fn rounds_left(&self, ship: ShipId) -> u32 {
        let waited = self.waited.get(&ship).copied().unwrap_or(0);
        WAIT_TIME.saturating_sub(waited) // stops at 0 instead of underflowing
    }
}

fn weaken_first_answer(clue: Clue, map_radius: u32) -> Clue {
    clue.weaken(map_radius, FIRST_ANSWER_WEAKENING).unwrap_or(clue)
}

// AI usage: this test module was generated with Claude (Anthropic, Claude Opus 5.5) from the prompts:
//
// "AI Q: generate some easy to read tests to try functionality"
// "Fai la code review di questo codice. Rispondi alle AI Q e genera i casi di test come indicato.
//  Spiegami anche come e cosa fare per dichiarare l'uso dell'AI secondo il documento del prof"
#[cfg(test)]
mod tests {
    use super::*;
    use common::clues::{Axis, Bound};
    use common::geometry::Cell;
    use common::islandtrait::types::Params;

    const SHIP_A: ShipId = ShipId(0);
    const SHIP_B: ShipId = ShipId(1);
    const SHIP_C: ShipId = ShipId(2);

    // The Clue used by most tests: "the Treasure is within 3 cells of (2, -1)".
    fn within_three() -> Clue {
        Clue::Within {
            centre: Cell { q: 2, r: -1 },
            radius: 3,
        }
    }

    // A new island holding `clue`, on a sea of radius 12.
    fn island_with(clue: Clue) -> MesianoIsland {
        MesianoIsland::new(IslandInit {
            clue,
            seed: 42,
            params: Params::default().with_archipelago_radius(12),
        })
    }

    // Pretends the Chart closed `n` rounds.
    fn pass_rounds(island: &mut MesianoIsland, n: u32) {
        for _ in 0..n {
            let next = island.round + 1;
            island.round_advance(next);
        }
    }

    // ---- mooring ----

    #[test]
    fn a_new_island_accepts_anybody() {
        let island = island_with(within_three());
        assert_eq!(island.can_moor(SHIP_A), MoorResponse::Accepted);
        assert!(!island.is_moored(SHIP_A));
    }

    #[test]
    fn only_one_ship_at_a_time() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        assert!(island.is_moored(SHIP_A));
        assert_eq!(island.can_moor(SHIP_B), MoorResponse::NoBerth);
    }

    #[test]
    fn a_moored_ship_cannot_moor_again() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        assert_eq!(island.can_moor(SHIP_A), MoorResponse::Refused);
    }

    #[test]
    fn leaving_frees_the_berth() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        island.leave_berth(SHIP_A);
        assert!(!island.is_moored(SHIP_A));
        assert_eq!(island.can_moor(SHIP_B), MoorResponse::Accepted);
    }

    // ---- clues ----

    #[test]
    fn a_ship_that_is_not_moored_gets_nothing() {
        let mut island = island_with(within_three());
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Refused);
    }

    #[test]
    fn the_first_clue_costs_three_rounds() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Wait(3));
        pass_rounds(&mut island, 1);
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Wait(2));
        pass_rounds(&mut island, 1);
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Wait(1));
    }

    #[test]
    fn the_first_clue_is_weakened_by_two() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        pass_rounds(&mut island, 3);
        let weaker = Clue::Within {
            centre: Cell { q: 2, r: -1 },
            radius: 5,
        };
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Respond(weaker));
        assert!(island.has_more_to_offer(SHIP_A));
    }

    #[test]
    fn the_full_clue_costs_three_more_rounds() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        pass_rounds(&mut island, 3);
        let _weaker = island.ask_clue(SHIP_A);
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Wait(3));
        pass_rounds(&mut island, 3);
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Respond(within_three()));
    }

    #[test]
    fn after_the_full_clue_there_is_nothing_more() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        pass_rounds(&mut island, 3);
        let _weaker = island.ask_clue(SHIP_A);
        pass_rounds(&mut island, 3);
        let _full = island.ask_clue(SHIP_A);
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::NothingMore);
        assert!(!island.has_more_to_offer(SHIP_A));
        assert_eq!(island.remaining_wait(SHIP_A), None);
    }

    #[test]
    fn each_kind_of_clue_is_weakened_by_two() {
        let cases = [
            (
                Clue::Beyond {
                    centre: Cell { q: 0, r: 0 },
                    radius: 5,
                },
                Clue::Beyond {
                    centre: Cell { q: 0, r: 0 },
                    radius: 3,
                },
            ),
            (
                Clue::HalfPlane {
                    axis: Axis::Q,
                    bound: Bound::AtLeast(1),
                },
                Clue::HalfPlane {
                    axis: Axis::Q,
                    bound: Bound::AtLeast(-1),
                },
            ),
            (
                Clue::Nearer {
                    a: Cell { q: 0, r: 0 },
                    b: Cell { q: 2, r: 0 },
                },
                Clue::Nearer {
                    a: Cell { q: 0, r: 0 },
                    b: Cell { q: 4, r: 0 },
                },
            ),
        ];
        for (original, weaker) in cases {
            let mut island = island_with(original);
            island.moor(SHIP_A);
            pass_rounds(&mut island, 3);
            assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Respond(weaker));
        }
    }

    #[test]
    fn a_nearer_that_cannot_be_weakened_is_given_in_full() {
        // Doubling the distance would put b outside a sea of radius 12.
        let original = Clue::Nearer {
            a: Cell { q: 0, r: 0 },
            b: Cell { q: 8, r: 0 },
        };
        let mut island = island_with(original);
        island.moor(SHIP_A);
        pass_rounds(&mut island, 3);
        assert_eq!(island.ask_clue(SHIP_A), IslandResponse::Respond(original));
        assert!(!island.has_more_to_offer(SHIP_A));
    }

    #[test]
    fn waiting_is_kept_when_a_ship_leaves() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        pass_rounds(&mut island, 2);
        island.leave_berth(SHIP_A);
        pass_rounds(&mut island, 10); // rounds spent away do not count
        assert_eq!(island.remaining_wait(SHIP_A), Some(1));
    }

    #[test]
    fn waiting_longer_than_needed_is_fine() {
        // The ship stays moored 5 rounds before asking: it can ask right away.
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        pass_rounds(&mut island, 5);
        assert_eq!(island.remaining_wait(SHIP_A), Some(0));
        assert!(matches!(island.ask_clue(SHIP_A), IslandResponse::Respond(_)));
    }

    #[test]
    fn every_ship_gets_the_full_clue_in_the_end() {
        let mut island = island_with(within_three());
        for ship in ShipId::ALL {
            island.moor(ship);
            pass_rounds(&mut island, 3);
            let _weaker = island.ask_clue(ship);
            pass_rounds(&mut island, 3);
            assert_eq!(island.ask_clue(ship), IslandResponse::Respond(within_three()));
            island.leave_berth(ship);
        }
    }

    // ---- services ----

    #[test]
    fn a_ship_is_repaired_only_the_first_time() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        assert_eq!(island.repair_hull(SHIP_A), OptionalServiceResponse::Accepted(1));
        island.leave_berth(SHIP_A);
        island.moor(SHIP_A);
        assert_eq!(island.repair_hull(SHIP_A), OptionalServiceResponse::Refused);
    }

    #[test]
    fn a_ship_with_the_weakened_clue_can_moor_again() {
        let mut island = island_with(within_three());
        island.moor(SHIP_A);
        pass_rounds(&mut island, 6);
        let _weaker = island.ask_clue(SHIP_A);
        island.leave_berth(SHIP_A);
        assert_eq!(island.can_moor(SHIP_A), MoorResponse::Accepted);
    }

    #[test]
    fn history_shows_the_rivals_but_not_who_asks() {
        let mut island = island_with(within_three()); // round 1
        island.moor(SHIP_A);
        pass_rounds(&mut island, 1); // round 2
        island.leave_berth(SHIP_A);
        island.moor(SHIP_B);
        pass_rounds(&mut island, 1); // round 3
        island.leave_berth(SHIP_B);
        island.moor(SHIP_C);
        let expected = BTreeMap::from([(SHIP_A, vec![1]), (SHIP_B, vec![2])]);
        assert_eq!(island.ask_history(SHIP_C), OptionalServiceResponse::Accepted(expected));
    }
}
