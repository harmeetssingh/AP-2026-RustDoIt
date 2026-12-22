//! Closing a round: the round number, the Islands' turn, and the end of the game (Protocol §8.2).

use std::collections::BTreeSet;
use std::mem;

use common::islandtrait::island::OptionalServiceResponse;
use common::messages::messages::info_types::{Outcome, ShipStanding};
use common::views::{Event, Report};

use crate::chart::{Chart, LOG_TARGET};
use crate::roster::Roster;
use crate::state::ROSTER;

impl<R: Roster> Chart<R> {
    /// Advances the round, gives every Island its turn, checks whether the game has ended,
    /// and returns every report of the round in the order it happened.
    ///
    /// Once the game has ended it only returns what is still queued.
    pub(crate) fn close_round(&mut self) -> Vec<Report> {
        if self.outcome.is_none() {
            self.round = self.round.saturating_add(1);
            self.islands_turn();
            if self.afloat_ids().is_empty() {
                self.outcome = Some(Outcome::AllSunk {
                    ranking: self.ranking(),
                });
            } else if self.round > self.params.round_cap {
                self.outcome = Some(Outcome::RoundCap {
                    ranking: self.ranking(),
                });
            }
        }
        let reports = mem::take(&mut self.pending);
        self.last_events.clone_from(&reports);
        reports
    }

    /// Each Island, in ascending identifier order, takes its turn, then serves every Ship
    /// moored there, in ascending identifier order.
    fn islands_turn(&mut self) {
        let round = self.round;
        for index in 0..self.islands.len() {
            self.islands[index].island.round_advance(round);
            let id = self.islands[index].id;
            for (ship_id, ship) in ROSTER.into_iter().zip(&mut self.ships) {
                if !ship.is_afloat() || ship.moored_at != Some(id) {
                    continue;
                }
                let slot = &mut self.islands[index];
                slot.record_visit(ship_id, round);

                if let OptionalServiceResponse::Accepted(points) = slot.island.repair_hull(ship_id) {
                    ship.hull = ship.hull.saturating_add(points).min(self.params.hull_strength);
                    self.pending.push(Report {
                        to: BTreeSet::from([ship_id]),
                        event: Event::Repaired {
                            island: id,
                            hull: ship.hull,
                        },
                    });
                }
                if let OptionalServiceResponse::Accepted(claimed) = slot.island.ask_history(ship_id) {
                    let visits = slot.filter_history(claimed);
                    self.pending.push(Report {
                        to: BTreeSet::from([ship_id]),
                        event: Event::Visitors { island: id, visits },
                    });
                }
            }
        }
    }

    /// Every Ship, ranked by the issued Clues it holds at full strength, then by identifier.
    fn ranking(&self) -> [ShipStanding; 6] {
        let mut ranking: [ShipStanding; 6] = std::array::from_fn(|i| {
            let ship = &self.ships[i];
            let full = ship
                .sunk
                .map_or_else(|| self.full_strength(&ship.clues), |sinking| sinking.full_clues);
            ShipStanding {
                ship: ROSTER[i],
                full_clues: u8::try_from(full).unwrap_or(u8::MAX),
                sunk_round: ship.sunk.map(|sinking| sinking.round),
            }
        });
        ranking.sort_by(|a, b| b.full_clues.cmp(&a.full_clues).then(a.ship.cmp(&b.ship)));
        log::info!(target: LOG_TARGET, "game over at round {}: {ranking:?}", self.round);
        ranking
    }
}
