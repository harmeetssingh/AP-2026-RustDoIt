//! Applying a legal action (Main §5.4–§5.7, §6.6).

use std::collections::BTreeSet;
use std::mem;

use common::geometry::{Map, Terrain};
use common::islandtrait::island::IslandResponse;
use common::messages::messages::info_types::Outcome;
use common::shared::ShipId;
use common::views::Event;

use crate::chart::{Chart, LOG_TARGET};
use crate::roster::Roster;
use crate::rules::Plan;
use crate::state::{ROSTER, Sinking, slot};

impl<R: Roster> Chart<R> {
    /// Carries out a plan that [`Chart::check`] has just approved for `ship`.
    pub(crate) fn execute(&mut self, ship: ShipId, plan: Plan) {
        let Some(me) = slot(ship) else { return };
        log::debug!(target: LOG_TARGET, "round {}: {ship:?} plays {plan:?}", self.round);
        match plan {
            Plan::Move { to } => {
                self.cast_off(me);
                self.ships[me].position = Some(to);
                if self.map.terrain(to) == Some(Terrain::Rock) {
                    let damage = self.params.hull_strength.div_ceil(2);
                    let to_tell = self.watchers(to);
                    self.report(to_tell, Event::StruckRock { ship });
                    self.damage(me, damage, None);
                }
            }
            Plan::Moor { island } => {
                self.cast_off(me);
                let round = self.round;
                let slot = &mut self.islands[island];
                slot.island.moor(ship);
                slot.record_visit(ship, round);
                let id = slot.id;
                self.ships[me].moored_at = Some(id);
                self.report(BTreeSet::from([ship]), Event::Moored { island: id });
            }
            Plan::AskClue { island } => self.ask_clue(me, ship, island),
            Plan::Bombard { target } => {
                let victim = ROSTER[target];
                if let Some(cell) = self.ships[target].afloat_at() {
                    let mut to_tell = self.watchers(cell);
                    to_tell.insert(victim);
                    self.report(
                        to_tell,
                        Event::Fired {
                            by: ship,
                            target: victim,
                        },
                    );
                }
                let hull_left = self.ships[target].hull.saturating_sub(self.params.bombard_damage);
                self.report(
                    BTreeSet::from([ship]),
                    Event::Hit {
                        target: victim,
                        hull_left,
                    },
                );
                self.damage(target, self.params.bombard_damage, Some(ship));
            }
            Plan::Propose { to } => self.ships[me].proposal = Some(ROSTER[to]),
            Plan::Accept { proposer } => {
                self.ships[me].ally = Some(ROSTER[proposer]);
                self.ships[proposer].ally = Some(ship);
                self.ships[me].proposal = None;
                self.ships[proposer].proposal = None;
                let everyone = self.afloat_ids();
                self.report(
                    everyone,
                    Event::AllianceFormed {
                        proposer: ROSTER[proposer],
                        accepter: ship,
                    },
                );
            }
            Plan::Break { ally } => {
                self.ships[me].ally = None;
                self.ships[ally].ally = None;
                let everyone = self.afloat_ids();
                self.report(
                    everyone,
                    Event::AllianceBroken {
                        by: ship,
                        with: ROSTER[ally],
                    },
                );
            }
            Plan::Declare => {
                let Some(cell) = self.ships[me].afloat_at() else { return };
                let everyone = self.afloat_ids();
                self.report(everyone, Event::Declared { ship, cell });
                if cell == self.treasure {
                    log::info!(target: LOG_TARGET, "round {}: {ship:?} found the Treasure", self.round);
                    self.outcome = Some(Outcome::Declared {
                        winner: ship,
                        treasure: cell,
                    });
                }
            }
            Plan::Hold => {}
        }
    }

    /// Leaves the berth the Ship in slot `me` holds, if any. Leaving is free.
    fn cast_off(&mut self, me: usize) {
        if let Some(id) = self.ships[me].moored_at.take()
            && let Some(island) = self.island_slot(id)
        {
            self.islands[island].island.leave_berth(ROSTER[me]);
        }
    }

    fn ask_clue(&mut self, me: usize, ship: ShipId, island: usize) {
        let treasure = self.treasure;
        let slot = &mut self.islands[island];
        let id = slot.id;
        let mut answer = slot.island.ask_clue(ship);
        if let IslandResponse::Respond(clue) = answer {
            if clue.holds(treasure) {
                self.ships[me].clues.insert(clue);
            } else {
                log::warn!(target: LOG_TARGET, "{id:?} answered {ship:?} with a false Clue; replaced by Refused");
                answer = IslandResponse::Refused;
            }
        }
        self.report(BTreeSet::from([ship]), Event::Answered { island: id, answer });
    }

    /// Takes `amount` hull points from the Ship in slot `target`, sinking it at zero.
    ///
    /// Damage is never trimmed to the hull that is left, but a hull is never recorded below zero.
    fn damage(&mut self, target: usize, amount: u32, by: Option<ShipId>) {
        let ship = &mut self.ships[target];
        ship.hull = ship.hull.saturating_sub(amount);
        if ship.hull == 0 {
            self.sink(target, by);
        }
    }

    /// Removes the Ship in slot `target` from the game, at once (Main §5.6).
    fn sink(&mut self, target: usize, by: Option<ShipId>) {
        let victim = ROSTER[target];
        let Some(cell) = self.ships[target].afloat_at() else {
            return;
        };
        let full_clues = self.full_strength(&self.ships[target].clues);
        let mut to_tell = self.watchers(cell);
        to_tell.remove(&victim);
        if let Some(killer) = by {
            to_tell.insert(killer);
        }

        self.cast_off(target);
        let round = self.round;
        let clues = mem::take(&mut self.ships[target].clues);
        {
            let ship = &mut self.ships[target];
            ship.hull = 0;
            ship.position = None;
            ship.proposal = None;
            ship.sunk = Some(Sinking { round, full_clues });
        }
        if let Some(ally) = self.ships[target].ally.take().and_then(slot) {
            self.ships[ally].ally = None;
        }
        for other in &mut self.ships {
            if other.proposal == Some(victim) {
                other.proposal = None;
            }
        }
        log::info!(target: LOG_TARGET, "round {round}: {victim:?} sank, by {by:?}");
        self.report(to_tell, Event::Sunk { ship: victim, by });

        if let Some(killer) = by
            && let Some(k) = slot(killer).filter(|&k| self.ships[k].is_afloat())
        {
            self.ships[k].clues.extend(clues.iter().copied());
            self.report(BTreeSet::from([killer]), Event::Inherited { from: victim, clues });
        }
    }
}
