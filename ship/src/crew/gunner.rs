//! The gunner: shoots only when one shot should sink the target

use std::collections::BTreeMap;

use common::geometry::{Cell, Map};
use common::messages::harness_prelude::Action;
use common::shared::ShipId;

use crate::bridge::guard;
use crate::crew::{Context, Pirate, Proposal, Reason, Rule};
use crate::memory::Memory;

/// Shoots a still rival that one shot should sink, only while we wait at an island
#[derive(Debug, Default)]
pub struct Gunner {
    /// Cell of each ship in sight at the last call of `propose`
    last_seen: BTreeMap<ShipId, Cell>,
}

impl<T: Map> Pirate<T> for Gunner {
    fn name(&self) -> &'static str {
        "Gunner"
    }

    /// Proposes at most one `Bombard`, only while we are moored and waiting to ask for a clue.
    ///
    /// The target must:
    /// - not be our ally
    /// - have a known hull of at most `bombard_damage`
    /// - be in the same cell as at the last call, so a ship just come into sight is never shot
    /// - pass the guard: afloat, in range and with nothing in between
    ///
    /// With more targets it picks the lowest hull, then the lowest id.
    ///
    /// The hull is the last one we know: we are not told when a rival repairs.
    fn propose(&mut self, mem: &Memory<T>, ctx: &Context<'_>) -> Vec<Proposal> {
        let state = &mem.state;
        let damage = mem.sea_map.params().bombard_damage;

        let mut waiting = false;
        if let Some(wait) = state.wait {
            waiting = state.moored && wait.ask_from_round > ctx.round;
        }

        let mut target: Option<ShipId> = None;
        let mut target_hull = 0;

        if waiting {
            for &(ship, cell) in &state.visible {
                if state.ally == Some(ship) {
                    continue;
                }
                // unknown hull: we can't tell if one shot is enough
                let Some(&hull) = state.rival_hulls.get(&ship) else {
                    continue;
                };
                if hull > damage {
                    continue;
                }
                // moved or just come into sight: the shot can miss
                if self.last_seen.get(&ship) != Some(&cell) {
                    continue;
                }
                if guard::check(mem, Action::Bombard { target: ship }).is_err() {
                    continue;
                }
                let better = match target {
                    None => true,
                    Some(old) => hull < target_hull || (hull == target_hull && ship < old),
                };
                if better {
                    target = Some(ship);
                    target_hull = hull;
                }
            }
        }

        self.last_seen.clear();
        for &(ship, cell) in &state.visible {
            self.last_seen.insert(ship, cell);
        }

        let mut proposals = Vec::new();
        if let Some(ship) = target {
            proposals.push(Proposal {
                action: Action::Bombard { target: ship },
                rule: Rule::SureShot,
                cost: 1,
                reason: Reason::SureShot {
                    target: ship,
                    hull: target_hull,
                },
            });
        }
        proposals
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use common::geometry::{DefaultMap, Terrain};
    use common::shared::{IslandId, Round};

    use super::*;
    use crate::bridge::stopwatch::Stopwatch;
    use crate::compute::routes::arrivals;
    use crate::memory::state::PendingWait;
    use crate::test_utils::{cell, map, memory};

    const ISLAND: IslandId = IslandId(0);
    const ROUND: Round = 10;
    const RIVAL: ShipId = ShipId(1);
    /// Two cells from us, exactly `bombard_range`
    const NEAR: Cell = Cell { q: 3, r: 0 };

    /// Radius 4, island at the centre: we are moored next to it and waiting
    fn waiting() -> Memory<DefaultMap> {
        let mut mem = memory(map(4, &[(cell(0, 0), Terrain::Island(ISLAND))]), 7);
        mem.state.position = cell(1, 0);
        mem.state.moored = true;
        mem.state.mooring = Some(ISLAND);
        mem.state.wait = Some(PendingWait {
            island: ISLAND,
            ask_from_round: ROUND + 5,
        });
        mem
    }

    /// [`waiting`] with [`RIVAL`] at `at`, one shot from sinking
    fn with_weak_rival(at: Cell) -> Memory<DefaultMap> {
        let mut mem = waiting();
        let damage = mem.sea_map.params().bombard_damage;
        add_rival(&mut mem, RIVAL, at, damage);
        mem
    }

    /// Puts `ship` in sight at `at` with a known `hull`
    fn add_rival(mem: &mut Memory<DefaultMap>, ship: ShipId, at: Cell, hull: u32) {
        mem.state.visible.push((ship, at));
        mem.state.rival_hulls.insert(ship, hull);
    }

    /// Calls `propose` in `round`
    ///
    /// # Panics
    ///
    /// Panics if our ship is not on water.
    fn propose_at(gunner: &mut Gunner, mem: &Memory<DefaultMap>, round: Round) -> Vec<Proposal> {
        let here = mem.here().expect("we are on water");
        let routes = arrivals(&mem.sea_map, here, round, 1, &BTreeSet::new(), false);
        let stopwatch = Stopwatch::unlimited();
        let ctx = Context {
            round,
            arrivals: &routes,
            stopwatch: &stopwatch,
        };
        gunner.propose(mem, &ctx)
    }

    /// Calls `propose` in the last round and in [`ROUND`] with the same memory, so every rival
    /// is still; returns the second answer
    fn propose_twice(mem: &Memory<DefaultMap>) -> Vec<Proposal> {
        let mut gunner = Gunner::default();
        propose_at(&mut gunner, mem, ROUND - 1);
        propose_at(&mut gunner, mem, ROUND)
    }

    /// The target of the only proposal, `None` if there are no proposals
    ///
    /// # Panics
    ///
    /// Panics if there is more than one proposal or it is not a `Bombard`.
    fn target(proposals: &[Proposal]) -> Option<ShipId> {
        match proposals {
            [] => None,
            [
                Proposal {
                    action: Action::Bombard { target },
                    ..
                },
            ] => Some(*target),
            _ => panic!("expected at most one shot: {proposals:?}"),
        }
    }

    #[test]
    fn shoots_a_still_rival_that_one_shot_sinks() {
        let mem = with_weak_rival(NEAR);
        let shot = Proposal {
            action: Action::Bombard { target: RIVAL },
            rule: Rule::SureShot,
            cost: 1,
            reason: Reason::SureShot {
                target: RIVAL,
                hull: mem.sea_map.params().bombard_damage,
            },
        };
        assert_eq!(propose_twice(&mem), vec![shot]);
    }

    #[test]
    fn no_shot_if_hull_is_unknown_or_too_high() {
        let mut mem = with_weak_rival(NEAR);
        mem.state.rival_hulls.clear();
        assert_eq!(propose_twice(&mem), vec![]);

        let too_high = mem.sea_map.params().bombard_damage + 1;
        mem.state.rival_hulls.insert(RIVAL, too_high);
        assert_eq!(propose_twice(&mem), vec![]);
    }

    #[test]
    fn no_shot_the_first_time_we_see_the_rival() {
        let mem = with_weak_rival(NEAR);
        assert_eq!(propose_at(&mut Gunner::default(), &mem, ROUND), vec![]);
    }

    #[test]
    fn no_shot_if_we_are_not_waiting() {
        let mut no_wait = with_weak_rival(NEAR);
        no_wait.state.wait = None;
        assert_eq!(propose_twice(&no_wait), vec![]);

        // the wait ends this round: it is time to ask, not to shoot
        let mut wait_over = with_weak_rival(NEAR);
        wait_over.state.wait = Some(PendingWait {
            island: ISLAND,
            ask_from_round: ROUND,
        });
        assert_eq!(propose_twice(&wait_over), vec![]);

        let mut not_moored = with_weak_rival(NEAR);
        not_moored.state.moored = false;
        assert_eq!(propose_twice(&not_moored), vec![]);
    }

    #[test]
    fn no_shot_if_the_rival_is_out_of_range() {
        let far = cell(4, 0);
        let mem = with_weak_rival(far);
        assert_eq!(mem.state.position.distance(far), mem.sea_map.params().bombard_range + 1);
        assert_eq!(propose_twice(&mem), vec![]);
    }

    #[test]
    fn picks_the_lowest_hull_then_the_lowest_id() {
        let mut mem = waiting();
        let damage = mem.sea_map.params().bombard_damage;
        add_rival(&mut mem, ShipId(3), NEAR, damage);
        add_rival(&mut mem, ShipId(1), cell(3, -1), damage);
        add_rival(&mut mem, ShipId(2), cell(3, -2), damage);
        assert_eq!(target(&propose_twice(&mem)), Some(ShipId(1)), "same hull: lowest id");

        mem.state.rival_hulls.insert(ShipId(2), damage - 1);
        assert_eq!(target(&propose_twice(&mem)), Some(ShipId(2)), "lowest hull");
    }
}
