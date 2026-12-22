//! The digger: goes to the last candidate cells and declares

use std::collections::BTreeSet;

use common::geometry::Map;
use common::messages::harness_prelude::Action;

use super::{Context, Pirate, Proposal, Reason, Rule, towards};
use crate::compute::digging::best_order;
use crate::compute::routes::{Arrivals, arrivals};
use crate::memory::Memory;
use crate::memory::sea_map::Ci;

/// Proposes only when few candidate cells are left
#[derive(Debug, Default)]
pub struct Digger {}

impl<T: Map> Pirate<T> for Digger {
    fn name(&self) -> &'static str {
        "Digger"
    }

    /// At most one proposal, by how many candidate cells are left:
    /// - one: sprint there, and declare once we are on it
    /// - 2 to `dig_max`: try them in the order of [`best_order`]
    /// - otherwise: nothing
    fn propose(&mut self, mem: &Memory<T>, ctx: &Context<'_>) -> Vec<Proposal> {
        let n = mem.beliefs.n();
        let proposal = if let Some(treasure) = mem.beliefs.single() {
            sprint(mem, ctx.arrivals, treasure)
        } else if (2..=mem.tuning.dig_max).contains(&n) {
            dig(mem, ctx, ctx.arrivals)
        } else {
            None
        };
        proposal.into_iter().collect()
    }
}

// one candidate: Declare if we are on it, else a step towards it (Sprint, cost = rounds to get there);
// None if it cannot be reached
fn sprint<T: Map>(mem: &Memory<T>, routes: &Arrivals, treasure: Ci) -> Option<Proposal> {
    if mem.here() == Some(treasure) {
        return Some(Proposal {
            action: Action::Declare,
            rule: Rule::Declare,
            cost: 0,
            reason: Reason::TreasureCertain,
        });
    }
    let round = routes.time(treasure)?;
    Some(Proposal {
        action: towards(mem, routes, treasure)?,
        rule: Rule::Sprint,
        cost: round,
        reason: Reason::ToTreasure { round },
    })
}

// 2 to dig_max candidates: Declare if we are on the first cell of the best order, else a step towards it
// (Dig, cost = average round a cell is tried); None if no order reaches every candidate
fn dig<T: Map>(mem: &Memory<T>, ctx: &Context<'_>, routes: &Arrivals) -> Option<Proposal> {
    let candidates = mem.beliefs.candidates();
    let mut from_here = Vec::new();
    for c in candidates {
        from_here.push(routes.time(*c).unwrap_or(u32::MAX));
    }
    if from_here.iter().all(|t| *t == u32::MAX) {
        return None;
    }

    // time between every pair of candidates
    let no_ships = BTreeSet::new();
    let rocks_ok = !mem.tuning.rocks_forbidden;
    let mut between = Vec::new();
    for &from in candidates {
        let route = arrivals(&mem.sea_map, from, ctx.round, mem.horizon(), &no_ships, rocks_ok);
        let mut row = Vec::new();
        for c in candidates {
            row.push(route.time(*c).unwrap_or(u32::MAX));
        }
        between.push(row);
    }

    let (order, sum) = best_order(&from_here, &between);
    if sum == u32::MAX {
        return None;
    }
    let k = u32::try_from(candidates.len()).ok()?;
    let cost = sum.div_ceil(k);
    let first_cell = *candidates.get(*order.first()?)?;

    let (action, reason) = if mem.here() == Some(first_cell) {
        (
            Action::Declare,
            Reason::TryCell {
                candidates: candidates.len(),
            },
        )
    } else {
        (
            towards(mem, routes, first_cell)?,
            Reason::ToDig {
                candidates: candidates.len(),
            },
        )
    };
    Some(Proposal {
        action,
        rule: Rule::Dig,
        cost,
        reason,
    })
}
#[cfg(test)]
mod tests {
    use common::geometry::{Cell, DefaultMap, Terrain};
    use common::shared::{Round, Seed};

    use super::*;
    use crate::bridge::stopwatch::Stopwatch;
    use crate::memory::beliefs::Beliefs;
    use crate::test_utils::{cell, map, memory};

    type Mem = Memory<DefaultMap>;

    const RADIUS: u32 = 5;
    const SEED: Seed = 7;
    const ROUND: Round = 10;
    const CENTRE: Cell = Cell { q: 0, r: 0 };

    /// A memory on an open sea, with the ship on its start corner
    fn open_sea() -> Mem {
        memory(map(RADIUS, &[]), SEED)
    }

    /// Only `cells` are left as candidates
    fn candidates(mem: &mut Mem, cells: &[Cell]) {
        let mut idx: Vec<Ci> = cells
            .iter()
            .map(|c| mem.sea_map.index(*c).expect("a water cell"))
            .collect();
        idx.sort_unstable();
        mem.beliefs = Beliefs::new(&idx);
    }

    /// Routes from our cell, as the brain computes them
    fn routes(mem: &Mem) -> Arrivals {
        let here = mem.here().expect("the ship is on water");
        arrivals(
            &mem.sea_map,
            here,
            ROUND,
            mem.horizon(),
            &BTreeSet::new(),
            !mem.tuning.rocks_forbidden,
        )
    }

    fn propose(mem: &Mem, routes: &Arrivals) -> Vec<Proposal> {
        let stopwatch = Stopwatch::unlimited();
        let ctx = Context {
            round: ROUND,
            arrivals: routes,
            stopwatch: &stopwatch,
        };
        Digger::default().propose(mem, &ctx)
    }

    #[test]
    fn many_candidates_give_no_proposal() {
        let mem = open_sea();
        assert!(mem.beliefs.n() > mem.tuning.dig_max);
        assert_eq!(propose(&mem, &routes(&mem)).len(), 0);
    }

    #[test]
    fn on_the_only_candidate_declares() {
        let mut mem = open_sea();
        candidates(&mut mem, &[CENTRE]);
        mem.state.position = CENTRE;
        let props = propose(&mem, &routes(&mem));
        assert_eq!(props.len(), 1);
        assert_eq!(props[0].action, Action::Declare);
        assert_eq!(props[0].rule, Rule::Declare);
    }

    #[test]
    fn far_from_the_only_candidate_sprints() {
        let mut mem = open_sea();
        candidates(&mut mem, &[CENTRE]);
        let routes = routes(&mem);
        let props = propose(&mem, &routes);
        assert_eq!(props.len(), 1);
        assert!(matches!(props[0].action, Action::Move { .. } | Action::Hold));
        assert_eq!(props[0].rule, Rule::Sprint);
        assert_eq!(Some(props[0].cost), routes.time(mem.sea_map.index(CENTRE).unwrap()));
    }

    #[test]
    fn on_one_of_two_candidates_declares_by_dig() {
        let mut mem = open_sea();
        candidates(&mut mem, &[CENTRE, cell(2, 0)]);
        mem.state.position = CENTRE;
        let props = propose(&mem, &routes(&mem));
        assert_eq!(props.len(), 1);
        assert_eq!(props[0].action, Action::Declare);
        assert_eq!(props[0].rule, Rule::Dig);
    }

    #[test]
    fn three_candidates_away_move_towards_one_by_dig() {
        let mut mem = open_sea();
        candidates(&mut mem, &[CENTRE, cell(1, 0), cell(-1, 0)]);
        let routes = routes(&mem);
        let props = propose(&mem, &routes);
        assert_eq!(props.len(), 1);
        assert_eq!(props[0].rule, Rule::Dig);
        let steps: Vec<Option<Action>> = mem
            .beliefs
            .candidates()
            .iter()
            .map(|c| towards(&mem, &routes, *c))
            .collect();
        assert!(steps.contains(&Some(props[0].action)));
    }

    #[test]
    fn candidate_walled_by_cliffs_gives_no_proposal() {
        let walled = cell(2, 0);
        let cliffs: Vec<(Cell, Terrain)> = walled.neighbours().into_iter().map(|c| (c, Terrain::Cliff)).collect();
        let mut mem = memory(map(RADIUS, &cliffs), SEED);
        candidates(&mut mem, &[walled]);
        assert_eq!(propose(&mem, &routes(&mem)).len(), 0);
    }
}
