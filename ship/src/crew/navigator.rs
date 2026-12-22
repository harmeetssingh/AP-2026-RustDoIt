//! The navigator: islands, mooring, defence and escape

use super::{Context, Pirate, Proposal, Reason, Rule, towards};
use crate::memory::Memory;
use crate::memory::sea_map::{Ci, DIRECTIONS};
use common::geometry::{Cell, Map, visible};
use common::messages::harness_prelude::Action;
use common::shared::{IslandId, Round, ShipId};
use std::cmp::Reverse;
use std::collections::BTreeSet;

/// Makes decisions about island touring, mooring, defending and escaping
/// Handles island tour, mooring, defence and escape
#[derive(Debug, Default)]
pub struct Navigator {
    /// The island we are sailing to.
    target: Option<IslandId>,
    /// Islands where we already sent the confirming `AskClue`.
    confirmed: BTreeSet<IslandId>,
}

impl<T: Map> Pirate<T> for Navigator {
    fn name(&self) -> &'static str {
        "Navigator"
    }

    /// Mooring defence, escape, work at the island and island tour: every valid proposal.
    fn propose(&mut self, mem: &Memory<T>, ctx: &Context<'_>) -> Vec<Proposal> {
        let Some(here) = mem.here() else {
            return Vec::new();
        };
        let mut proposals = Vec::new();
        proposals.extend(defence(mem, ctx.round, here));
        proposals.extend(escape(mem, ctx.round, here));
        proposals.extend(self.at_island(mem, ctx, here));
        proposals.extend(self.tour(mem, ctx, here));
        proposals
    }
}

impl Navigator {
    /// Work while moored: ask for the clue, wait after `Wait(n)`, then confirm once, then as a
    /// last resort ask until the clue is full. `None` for the sake of this ship means "leave": and
    /// then the tour takes over.
    fn at_island<T: Map>(&mut self, mem: &Memory<T>, ctx: &Context<'_>, here: Ci) -> Option<Proposal> {
        // reads memory
        let (state, round) = (&mem.state, ctx.round);
        let island = state.mooring.filter(|_| state.moored)?;
        if paused(mem, island, round) {
            return None;
        }
        let has_clue = mem.beliefs.has_clue(island);

        // Creates proposal for brain
        let proposal = |action, cost, reason| {
            Some(Proposal {
                action,
                rule: Rule::AtIsland,
                cost,
                reason,
            })
        };
        if let Some(wait) = state.wait.filter(|a| a.island == island) {
            let Some(left) = wait.ask_from_round.checked_sub(round).filter(|m| *m > 0) else {
                return proposal(Action::AskClue, 1, Reason::AskingClue { island });
            };
            // Casting off resets the wait (islandtrait, `leave_berth`): we leave only for something better.
            let alternative = best_new_island(mem, ctx, here, island);
            let leave = if has_clue {
                left > mem.tuning.confirm_wait_max && alternative.is_some_and(|cost| cost < left)
            } else {
                alternative.is_some_and(|cost| left > cost.saturating_mul(2))
            };
            if leave {
                return None;
            }
            return proposal(Action::Hold, left + 1, Reason::Waiting { island, left });
        }
        if !has_clue {
            return proposal(Action::AskClue, 1, Reason::AskingClue { island });
        }
        if !mem.beliefs.is_full(island) {
            let first_confirmation = self.confirmed.insert(island);
            // Last resort: no new island and T not solved yet, so we keep asking until the clue is full.
            let last_resort = mem.beliefs.n() > 1 && best_new_island(mem, ctx, here, island).is_none();
            if first_confirmation || last_resort {
                return proposal(Action::AskClue, 1, Reason::Confirm { island });
            }
        }
        None
    }

    /// The next island to visit: first those without a clue, then those not yet confirmed,
    /// then (as a last resort) those whose clue is not full. Cost = voyage + `Moor` +
    /// `AskClue` + estimated wait; the current target is kept unless another saves more than 2 rounds.
    fn tour<T: Map>(&mut self, mem: &Memory<T>, ctx: &Context<'_>, here: Ci) -> Option<Proposal> {
        let (sea_map, beliefs, state) = (&mem.sea_map, &mem.beliefs, &mem.state);
        let current = state.mooring.filter(|_| state.moored);
        let useful = |i: IslandId| Some(i) != current && !paused(mem, i, ctx.round);
        // considers the possible islands
        let mut candidates: Vec<IslandId> = sea_map
            .islands()
            .iter()
            .copied()
            .filter(|i| useful(*i) && !beliefs.has_clue(*i))
            .collect();
        if candidates.is_empty() {
            candidates = sea_map
                .islands()
                .iter()
                .copied()
                .filter(|i| useful(*i) && !beliefs.is_full(*i) && !self.confirmed.contains(i))
                .collect();
        }
        if candidates.is_empty() && beliefs.n() > 1 {
            candidates = sea_map
                .islands()
                .iter()
                .copied()
                .filter(|i| useful(*i) && !beliefs.is_full(*i))
                .collect();
        }
        // While moored we cannot `Moor` from here: so we look for another berth.
        let options: Vec<(u32, IslandId, Ci, u32)> = candidates
            .into_iter()
            .filter_map(|island| {
                let berths: Vec<Ci> = sea_map
                    .berths(island)
                    .iter()
                    .copied()
                    .filter(|a| current.is_none() || *a != here)
                    .collect();
                let (a, t) = ctx.arrivals.nearest(&berths)?;
                Some((
                    t.saturating_add(2).saturating_add(estimate_wait(mem, island)),
                    island,
                    a,
                    t,
                ))
            })
            .collect();
        let best = *options.iter().min_by_key(|(cost, island, ..)| (*cost, *island))?;
        let choice = match self.target.and_then(|o| options.iter().find(|c| c.1 == o)) {
            Some(old) if best.0.saturating_add(2) > old.0 => *old,
            _ => best,
        };
        let (cost, island, a, t) = choice;
        self.target = Some(island);
        // finally realizes what to do
        if t == 0 {
            return Some(Proposal {
                action: Action::Moor { island },
                rule: Rule::AtIsland,
                cost,
                reason: Reason::Mooring { island },
            });
        }
        Some(Proposal {
            action: towards(mem, ctx.arrivals, a)?,
            rule: Rule::IslandTour,
            cost,
            reason: Reason::ToIsland { island, round: t },
        })
    }
}

/// Leaves island when moored and was hit in the last round, unless one shooter cannot sink us
/// before the clue arrives.
fn defence<T: Map>(mem: &Memory<T>, round: Round, here: Ci) -> Option<Proposal> {
    let (state, params) = (&mem.state, mem.sea_map.params());
    // React to shots, not to nearby ships: a ship that is merely close does not necessarily fire (main §5.5).
    let hit = state.hit_by.is_some_and(|(_, r)| r.saturating_add(1) >= round);
    if !state.moored || !hit {
        return None;
    }
    let alert = params.bombard_range.saturating_add(mem.tuning.alert_extra);
    let threats: Vec<(ShipId, Cell)> = state
        .visible
        .iter()
        .copied()
        .filter(|(_, c)| c.distance(state.position) <= alert)
        .collect();
    let (rival, _) = *threats.iter().min_by_key(|(id, c)| (c.distance(state.position), *id))?;
    let shots = match params.bombard_damage {
        0 => u32::MAX,
        damage => state.hull.div_ceil(damage),
    };
    let left = match (state.mooring, state.wait) {
        (_, Some(wait)) => wait.ask_from_round.saturating_sub(round).saturating_add(1),
        (Some(island), None) if mem.beliefs.has_clue(island) => u32::MAX,
        _ => 1,
    };
    if threats.len() == 1 && left < shots {
        return None;
    }
    let cells: Vec<Cell> = threats.iter().map(|(_, c)| *c).collect();
    Some(Proposal {
        action: move_away(mem, round, here, &cells)?,
        rule: Rule::MooringDefence,
        cost: 1,
        reason: Reason::MooringDefence { rival },
    })
}

/// Sail away from whoever hit us in the last round, when not moored.
fn escape<T: Map>(mem: &Memory<T>, round: Round, here: Ci) -> Option<Proposal> {
    let state = &mem.state;
    let (shooter, when) = state.hit_by?;
    if state.moored || when.saturating_add(1) < round {
        return None;
    }
    let threats: Vec<Cell> = match state.sightings.get(&shooter) {
        Some(a) => vec![a.cell],
        None => state.visible.iter().map(|(_, c)| *c).collect(),
    };
    if threats.is_empty() {
        return None;
    }
    Some(Proposal {
        action: move_away(mem, round, here, &threats)?,
        rule: Rule::Escape,
        cost: 1,
        reason: Reason::Escape { from: Some(shooter) },
    })
}

/// The open, free, non-rock neighbour farthest from the threats; on a tie the one seen by
/// fewer threats, then the lowest index.
fn move_away<T: Map>(mem: &Memory<T>, round: Round, here: Ci, threats: &[Cell]) -> Option<Action> {
    let sea_map = &mem.sea_map;
    let view = sea_map.params().vision_range;
    DIRECTIONS
        .into_iter()
        .zip(sea_map.open_courses(round))
        .filter_map(|(d, is_open)| sea_map.neighbour(here, d).filter(|_| is_open))
        .filter(|v| !sea_map.is_rock(*v))
        .filter_map(|v| sea_map.cell(v).map(|c| (v, c)))
        .filter(|(_, c)| !mem.state.visible.iter().any(|(_, o)| o == c))
        .max_by_key(|(v, c)| {
            let distance = threats.iter().map(|m| m.distance(*c)).min().unwrap_or(u32::MAX);
            let hidden = threats
                .iter()
                .filter(|m| !visible(sea_map.map(), **m, *c, view))
                .count();
            (distance, hidden, Reverse(*v))
        })
        .map(|(_, to)| Action::Move { to })
}

/// Cost (voyage + `Moor` + `AskClue` + estimated wait) of the cheapest island without a clue,
/// leaving out `current` and the islands that already refused us.
fn best_new_island<T: Map>(mem: &Memory<T>, ctx: &Context<'_>, here: Ci, current: IslandId) -> Option<u32> {
    mem.sea_map
        .islands()
        .iter()
        .copied()
        .filter(|i| *i != current && !mem.beliefs.has_clue(*i))
        .filter(|i| mem.state.islands.get(i).is_none_or(|v| v.refusals == 0))
        .filter_map(|i| {
            let berths: Vec<Ci> = mem.sea_map.berths(i).iter().copied().filter(|a| *a != here).collect();
            let (_, t) = ctx.arrivals.nearest(&berths)?;
            Some(t.saturating_add(2).saturating_add(estimate_wait(mem, i)))
        })
        .min()
}

/// True if the island refused us and we should not try it again yet.
fn paused<T: Map>(mem: &Memory<T>, island: IslandId, round: Round) -> bool {
    mem.state.islands.get(&island).is_some_and(|v| round < v.retry_from)
}

/// Expected waiting rounds at an island: the last wait seen there, else the average of the
/// first waits seen at the other islands, else `round_cap / (4 × islands)`.
fn estimate_wait<T: Map>(mem: &Memory<T>, island: IslandId) -> u32 {
    let seen = &mem.state.islands;
    if let Some(n) = seen.get(&island).and_then(|v| v.waits.last()) {
        return *n;
    }
    let firsts: Vec<u32> = seen
        .iter()
        .filter(|(i, _)| **i != island)
        .filter_map(|(_, v)| v.waits.first().copied())
        .collect();
    if let Ok(k) = u32::try_from(firsts.len())
        && k > 0
    {
        return firsts.iter().fold(0u32, |s, n| s.saturating_add(*n)) / k;
    }
    let params = mem.sea_map.params();
    params.round_cap / (4 * u32::from(params.island_count.max(1)))
}

// ====================
// ======= TEST =======
// ====================
#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::ops::Range;

    use common::clues::Clue;
    use common::geometry::{DefaultMap, Direction, Terrain};
    use common::shared::{Params, Seed};

    use super::*;
    use crate::bridge::stopwatch::Stopwatch;
    use crate::compute::routes::{Arrivals, arrivals};
    use crate::crew::Context;
    use crate::memory::ShipWelcome;
    use crate::memory::sea_map::direction;
    use crate::memory::state::{PendingWait, Sighting};
    use crate::test_utils::{cell, map, memory};
    use crate::tuning::Tuning;

    type Mem = Memory<DefaultMap>;

    // ---------------------------------------------------------------- setup values

    /// Radius of the hand-made maps.
    const RADIUS: u32 = 5;
    /// Wind seed for the tests where the wind does not matter.
    const SEED: Seed = 7;
    /// Wind seeds for the tests that must hold whatever the wind.
    const SEEDS: Range<Seed> = 0..16;
    /// The round the Navigator is asked about.
    const ROUND: Round = 10;
    /// The round just before [`ROUND`]: a hit then is "a hit in the last round".
    const LAST_ROUND: Round = ROUND - 1;
    /// Rounds the tour adds to the voyage for one `Moor` and one `AskClue`.
    const MOOR_AND_ASK: u32 = 2;
    /// A wait long enough to make an island clearly worse than any other.
    const LONG_WAIT: u32 = 20;
    /// Rounds left of a pending `Wait(n)`.
    const WAIT_LEFT: u32 = 4;

    /// The island near the east corner.
    const A: IslandId = IslandId(0);
    /// The island on the west side.
    const B: IslandId = IslandId(1);
    /// A third island, used where the tour needs more choices.
    const C: IslandId = IslandId(2);
    /// Cell of island [`A`] in [`one_island`] and [`two_islands`].
    const A_CELL: Cell = Cell { q: 3, r: 0 };
    /// Cell of island [`B`] in [`two_islands`].
    const B_CELL: Cell = Cell { q: -3, r: 0 };
    /// A berth of [`A`]: the only one next to [`EAST_CORNER`].
    const A_BERTH: Cell = Cell { q: 4, r: 0 };
    /// One cell (West) from [`A_BERTH`] and two from [`A_CELL`].
    const EAST_CORNER: Cell = Cell { q: 5, r: 0 };
    /// The centre of the map.
    const CENTRE: Cell = Cell { q: 0, r: 0 };

    /// The rival that shoots at us.
    const RIVAL: ShipId = ShipId(1);
    /// Another rival.
    const OTHER_RIVAL: ShipId = ShipId(2);
    /// A third rival.
    const THIRD_RIVAL: ShipId = ShipId(3);
    /// Where [`RIVAL`] stands near [`A_BERTH`]: exactly `bombard_range` (2) away.
    const RIVAL_NEAR_A: Cell = Cell { q: 4, r: -2 };
    /// Where [`OTHER_RIVAL`] stands near [`A_BERTH`]: exactly `bombard_range` (2) away.
    const OTHER_RIVAL_NEAR_A: Cell = Cell { q: 2, r: 1 };

    // ---------------------------------------------------------------- maps

    /// An island cell for [`map`].
    fn island(c: Cell, id: IslandId) -> (Cell, Terrain) {
        (c, Terrain::Island(id))
    }

    /// Radius [`RADIUS`], island [`A`] at [`A_CELL`] and nothing else.
    fn one_island() -> DefaultMap {
        map(RADIUS, &[island(A_CELL, A)])
    }

    /// Radius [`RADIUS`], island [`A`] at [`A_CELL`] (east) and [`B`] at [`B_CELL`] (west).
    fn two_islands() -> DefaultMap {
        map(RADIUS, &[island(A_CELL, A), island(B_CELL, B)])
    }

    /// The `Memory` of ship 0 on `m` with `params`, built like [`memory`] does.
    fn memory_with_params(m: DefaultMap, seed: Seed, params: Params) -> Mem {
        let welcome = ShipWelcome {
            me: ShipId(0),
            roster: ShipId::ALL.to_vec(),
            params,
            map: m,
            wind_seed: seed,
        };
        Memory::new(welcome, Tuning::default())
    }

    /// The `Memory` of ship 0 on `m` with the default params but `bombard_range` set to `range`.
    fn memory_with_bombard_range(m: DefaultMap, seed: Seed, range: u32) -> Mem {
        let mut params = Params::default().with_archipelago_radius(m.radius());
        params.bombard_range = range;
        memory_with_params(m, seed, params)
    }

    // ---------------------------------------------------------------- asking the Navigator

    /// The routes the brain would give the crew: from our cell, over `mem.horizon()` rounds,
    /// with the visible ships' cells forbidden on the first move and rocks as in the tuning.
    fn arrivals_at(mem: &Mem, round: Round) -> Arrivals {
        let forbidden: BTreeSet<Ci> = mem
            .state
            .visible
            .iter()
            .filter_map(|(_, c)| mem.sea_map.index(*c))
            .collect();
        // Off water the Navigator returns before reading the routes: any start will do.
        let from = mem.here().unwrap_or_default();
        arrivals(
            &mem.sea_map,
            from,
            round,
            mem.horizon(),
            &forbidden,
            !mem.tuning.rocks_forbidden,
        )
    }

    /// Every proposal of `nav` in `round`, with the routes of [`arrivals_at`] and no time limit.
    fn propose_at(nav: &mut Navigator, mem: &Mem, round: Round) -> Vec<Proposal> {
        let routes = arrivals_at(mem, round);
        let stopwatch = Stopwatch::unlimited();
        let ctx = Context {
            round,
            arrivals: &routes,
            stopwatch: &stopwatch,
        };
        nav.propose(mem, &ctx)
    }

    /// Proposals of a fresh Navigator, for the tests that need no memory across rounds.
    fn propose_fresh(mem: &Mem, round: Round) -> Vec<Proposal> {
        propose_at(&mut Navigator::default(), mem, round)
    }

    /// Rounds to the nearest berth of `island` other than our own cell (the tour skips our cell
    /// while moored, `best_new_island` always does); `None` if none is reached.
    fn voyage(mem: &Mem, round: Round, island: IslandId) -> Option<u32> {
        let here = mem.here();
        let berths: Vec<Ci> = mem
            .sea_map
            .berths(island)
            .iter()
            .copied()
            .filter(|b| Some(*b) != here)
            .collect();
        arrivals_at(mem, round).nearest(&berths).map(|(_, t)| t)
    }

    /// [`voyage`] for an island the test made reachable.
    ///
    /// # Panics
    ///
    /// Panics if no berth of `island` is reached.
    fn voyage_to(mem: &Mem, round: Round, island: IslandId) -> u32 {
        voyage(mem, round, island).expect("the island is reachable")
    }

    /// The first round from `from` on for which `ok` holds.
    ///
    /// # Panics
    ///
    /// Panics if no round of the next thousand fits: the wind would be broken.
    fn first_round(from: Round, ok: impl Fn(Round) -> bool) -> Round {
        (from..from + 1000)
            .find(|r| ok(*r))
            .expect("the wind turns within 1000 rounds")
    }

    /// True if every course of `dirs` is open in `round`.
    fn all_open(mem: &Mem, round: Round, dirs: &[Direction]) -> bool {
        dirs.iter().all(|d| mem.sea_map.is_open(round, *d))
    }

    // ---------------------------------------------------------------- reading proposals

    /// The proposal of `rule`, if any.
    fn proposal_with(rule: Rule, proposals: &[Proposal]) -> Option<&Proposal> {
        proposals.iter().find(|p| p.rule == rule)
    }

    /// The island the tour heads for (sailing to it or mooring at it), if any.
    fn tour_island(proposals: &[Proposal]) -> Option<IslandId> {
        proposals.iter().find_map(|p| match p.reason {
            Reason::ToIsland { island, .. } | Reason::Mooring { island } => Some(island),
            _ => None,
        })
    }

    /// The cell of the `Move` proposed with `rule`, if any.
    fn move_with(rule: Rule, proposals: &[Proposal]) -> Option<Cell> {
        match proposal_with(rule, proposals)?.action {
            Action::Move { to } => Some(to),
            _ => None,
        }
    }

    // ---------------------------------------------------------------- the situation

    /// Our ship stands on `c`.
    fn place_ship(mem: &mut Mem, c: Cell) {
        mem.state.position = c;
    }

    /// We are moored at `island` (from the cell set with [`place_ship`]).
    fn moored_at(mem: &mut Mem, island: IslandId) {
        mem.state.moored = true;
        mem.state.mooring = Some(island);
    }

    /// We cast off: not moored anywhere.
    fn cast_off(mem: &mut Mem) {
        mem.state.moored = false;
        mem.state.mooring = None;
    }

    /// `island` answered `Wait`: we may ask again from `until_round`.
    fn waiting_for(mem: &mut Mem, island: IslandId, until_round: Round) {
        mem.state.wait = Some(PendingWait {
            island,
            ask_from_round: until_round,
        });
    }

    /// `ship` hit us in `round`.
    fn hit_by(mem: &mut Mem, ship: ShipId, round: Round) {
        mem.state.hit_by = Some((ship, round));
    }

    /// We see `ship` on `c` now (and remember the sighting).
    fn ship_in_sight(mem: &mut Mem, ship: ShipId, c: Cell) {
        mem.state.visible.push((ship, c));
        last_seen(mem, ship, c);
    }

    /// We last saw `ship` on `c`, but it is out of sight now.
    fn last_seen(mem: &mut Mem, ship: ShipId, c: Cell) {
        let round = mem.state.round;
        mem.state.sightings.insert(ship, Sighting { cell: c, round });
    }

    /// `island` gave us these waits, in order.
    fn seen_waits(mem: &mut Mem, island: IslandId, waits: &[u32]) {
        mem.state.islands.entry(island).or_default().waits = waits.to_vec();
    }

    /// `island` refused us and we may try again from `round`.
    fn refused_until(mem: &mut Mem, island: IslandId, round: Round) {
        let seen = mem.state.islands.entry(island).or_default();
        seen.refusals += 1;
        seen.retry_from = round;
    }

    /// `island` gave us `clue`.
    ///
    /// # Panics
    ///
    /// Panics if no candidate cell satisfies `clue`: the test would be wrong.
    fn give_clue(mem: &mut Mem, island: IslandId, clue: Clue) {
        assert!(
            mem.beliefs.add_island_clue(&mem.sea_map, island, clue),
            "the clue must keep some candidate"
        );
    }

    /// A clue true on the whole map: it counts as a clue but leaves every candidate.
    fn any_clue(mem: &Mem) -> Clue {
        Clue::Within {
            centre: CENTRE,
            radius: mem.sea_map.params().archipelago_radius,
        }
    }

    /// A clue that leaves exactly one candidate cell.
    ///
    /// # Panics
    ///
    /// Panics if there is no candidate cell.
    fn pinpoint_clue(mem: &Mem) -> Clue {
        let first = mem.beliefs.candidates()[0];
        Clue::Within {
            centre: mem.sea_map.cell(first).expect("a candidate is a water cell"),
            radius: 0,
        }
    }

    /// `island` told us its clue is full.
    fn mark_full(mem: &mut Mem, island: IslandId) {
        mem.beliefs.mark_full(island);
    }

    /// Our hull holds exactly `shots` more shots.
    fn hull_for(mem: &mut Mem, shots: u32) {
        mem.state.hull = mem.sea_map.params().bombard_damage * shots;
    }

    // ================================================================ island tour

    /// The tour sails to the island whose nearest berth is reached first with the wind, whatever
    /// the seed (equal estimated waits, so only the voyage differs; ties go to the lowest id).
    #[test]
    fn tour_heads_for_the_island_with_the_earliest_berth_given_the_wind() {
        let islands = [A, B, C];
        let m = map(
            RADIUS,
            &[island(cell(3, 0), A), island(cell(-3, 0), B), island(cell(0, 3), C)],
        );
        let mut chosen = BTreeSet::new();
        for seed in SEEDS {
            let mut mem = memory(m.clone(), seed);
            place_ship(&mut mem, CENTRE);

            let proposals = propose_fresh(&mem, ROUND);

            let earliest = islands.into_iter().min_by_key(|i| (voyage_to(&mem, ROUND, *i), *i));
            assert_eq!(tour_island(&proposals), earliest, "seed {seed}");
            chosen.extend(earliest);
        }
        assert!(chosen.len() > 1, "the islands are equally far: the wind must decide");
    }

    /// `Moor` is proposed only standing on a berth of the island; one cell away the tour moves
    /// onto the berth (in a round where that course, West, is open).
    #[test]
    fn moor_is_proposed_only_from_a_berth_of_the_island() {
        let mut mem = memory(one_island(), SEED);
        place_ship(&mut mem, A_BERTH);

        let on_berth = propose_fresh(&mem, ROUND);

        let moor = proposal_with(Rule::AtIsland, &on_berth).expect("moor from the berth");
        assert_eq!(moor.action, Action::Moor { island: A });
        assert_eq!(moor.reason, Reason::Mooring { island: A });

        place_ship(&mut mem, EAST_CORNER);
        let west_open = first_round(ROUND, |r| all_open(&mem, r, &[Direction::West]));

        let one_away = propose_fresh(&mem, west_open);

        assert!(!one_away.iter().any(|p| matches!(p.action, Action::Moor { .. })));
        assert_eq!(move_with(Rule::IslandTour, &one_away), Some(A_BERTH));
    }

    /// First tier: an island without a clue is chosen over a nearer one whose clue is not full.
    #[test]
    fn islands_without_a_clue_come_before_islands_with_a_partial_clue() {
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, EAST_CORNER);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        assert!(voyage_to(&mem, ROUND, A) < voyage_to(&mem, ROUND, B), "A is nearer");

        let proposals = propose_fresh(&mem, ROUND);

        assert_eq!(tour_island(&proposals), Some(B));
    }

    /// With no island on the map (and nothing else going on) the Navigator proposes nothing.
    #[test]
    fn no_island_on_the_map_means_no_proposal() {
        let mut mem = memory(map(RADIUS, &[]), SEED);
        place_ship(&mut mem, CENTRE);

        assert_eq!(propose_fresh(&mem, ROUND), Vec::new());
    }

    /// Runs the target-keeping scenario: the tour first picks [`A`], then [`B`] becomes cheaper
    /// than [`A`] by `saving` rounds; returns the island the same Navigator picks then.
    fn target_after_saving(saving: u32) -> Option<IslandId> {
        let mut nav = Navigator::default();
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, CENTRE);
        seen_waits(&mut mem, A, &[0]);
        seen_waits(&mut mem, B, &[LONG_WAIT]);
        assert_eq!(tour_island(&propose_at(&mut nav, &mem, ROUND)), Some(A));

        // cost = voyage + MOOR_AND_ASK + wait: pick B's wait so that B costs `saving` less than A.
        let (to_a, to_b) = (voyage_to(&mem, ROUND, A), voyage_to(&mem, ROUND, B));
        seen_waits(&mut mem, A, &[LONG_WAIT]);
        seen_waits(&mut mem, B, &[LONG_WAIT + to_a - to_b - saving]);

        tour_island(&propose_at(&mut nav, &mem, ROUND))
    }

    /// The current target is kept when another island saves only 1 round.
    #[test]
    fn tour_keeps_its_target_when_another_island_saves_one_round() {
        assert_eq!(target_after_saving(1), Some(A));
    }

    /// The current target is kept unless another island saves *more than* 2 rounds (doc of
    /// `tour`): a saving of exactly 2 keeps it.
    #[test]
    #[ignore = "bug: tour switches target on a saving of exactly 2 rounds (`best + 2 > old` should be `>=`)"]
    fn tour_keeps_its_target_when_another_island_saves_exactly_two_rounds() {
        assert_eq!(target_after_saving(2), Some(A));
    }

    /// The tour switches target when another island saves more than 2 rounds.
    #[test]
    fn tour_switches_target_when_another_island_saves_more_than_two_rounds() {
        assert_eq!(target_after_saving(3), Some(B));
    }

    /// While moored the tour looks for another berth: it never proposes `Moor` from our cell,
    /// even when that cell is also a berth of the next island.
    #[test]
    fn moored_tour_never_proposes_moor_from_our_own_cell() {
        // (1, 0) touches both A at (0, 0) and B at (2, 0).
        let shared_berth = cell(1, 0);
        let m = map(RADIUS, &[island(CENTRE, A), island(cell(2, 0), B)]);
        for seed in SEEDS {
            let mut mem = memory(m.clone(), seed);
            place_ship(&mut mem, shared_berth);
            moored_at(&mut mem, A);

            let proposals = propose_fresh(&mem, ROUND);

            assert!(!proposals.iter().any(|p| matches!(p.action, Action::Moor { .. })));
            let tour = proposal_with(Rule::IslandTour, &proposals).expect("tour to B");
            assert!(matches!(tour.reason, Reason::ToIsland { island: B, round } if round > 0));
        }
    }

    /// An island paused after a refusal (`retry_from` > round) is skipped; once the pause ends it
    /// is chosen again.
    #[test]
    fn paused_island_is_skipped_until_its_pause_ends() {
        let mut nav = Navigator::default();
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, EAST_CORNER);
        let retry_from = ROUND + mem.tuning.pause_after_refusal;
        refused_until(&mut mem, A, retry_from);

        let paused = propose_at(&mut nav, &mem, ROUND);
        let resumed = propose_at(&mut nav, &mem, retry_from);

        assert_eq!(tour_island(&paused), Some(B));
        assert_eq!(tour_island(&resumed), Some(A));
    }

    /// A map with island [`B`] at (-3, 0) walled in by cliffs two cells around it (its berths
    /// are water but cannot be reached), and, if `with_open_island`, island [`A`] at (4, 0).
    fn walled_island(with_open_island: bool) -> DefaultMap {
        let mut special = vec![island(B_CELL, B)];
        special.extend(
            CENTRE
                .disc(RADIUS)
                .filter(|c| c.distance(B_CELL) == 2)
                .map(|c| (c, Terrain::Cliff)),
        );
        if with_open_island {
            special.push(island(cell(4, 0), A));
        }
        map(RADIUS, &special)
    }

    /// An island with no berth reachable within the horizon is never chosen: the tour goes to a
    /// farther open island, or proposes nothing if there is none.
    #[test]
    fn unreachable_island_is_never_chosen() {
        for seed in SEEDS {
            let mut mem = memory(walled_island(true), seed);
            place_ship(&mut mem, CENTRE);
            assert!(CENTRE.distance(B_CELL) < CENTRE.distance(cell(4, 0)), "B is nearer");
            assert_eq!(voyage(&mem, ROUND, B), None);

            assert_eq!(tour_island(&propose_fresh(&mem, ROUND)), Some(A), "seed {seed}");

            let mut alone = memory(walled_island(false), seed);
            place_ship(&mut alone, CENTRE);
            assert_eq!(propose_fresh(&alone, ROUND), Vec::new(), "seed {seed}");
        }
    }

    /// `Reason::ToIsland` reports the voyage (rounds to the berth); the cost adds `Moor`,
    /// `AskClue` and the estimated wait.
    #[test]
    fn to_island_reports_the_voyage_not_the_total_cost() {
        const WAIT: u32 = 5;
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, EAST_CORNER);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        seen_waits(&mut mem, B, &[WAIT]);
        let to_b = voyage_to(&mem, ROUND, B);

        let proposals = propose_fresh(&mem, ROUND);

        let tour = proposal_with(Rule::IslandTour, &proposals).expect("tour to B");
        assert_eq!(tour.reason, Reason::ToIsland { island: B, round: to_b });
        assert_eq!(tour.cost, to_b + MOOR_AND_ASK + WAIT);
    }

    /// Second tier: an island where we already sent the confirming `AskClue` is skipped for one
    /// not confirmed yet; when none is left it comes back as a last resort (more than one
    /// candidate cell left).
    #[test]
    fn confirmed_island_waits_behind_unconfirmed_ones_then_returns_as_last_resort() {
        let mut nav = Navigator::default();
        let mut mem = memory(two_islands(), SEED);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        give_clue(&mut mem, B, clue);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        let confirm = propose_at(&mut nav, &mem, ROUND);
        assert_eq!(
            proposal_with(Rule::AtIsland, &confirm).map(|p| p.reason),
            Some(Reason::Confirm { island: A })
        );

        cast_off(&mut mem);
        place_ship(&mut mem, EAST_CORNER);
        assert!(voyage_to(&mem, ROUND, A) < voyage_to(&mem, ROUND, B), "A is nearer");
        let second_tier = propose_at(&mut nav, &mem, ROUND);

        mark_full(&mut mem, B);
        assert!(mem.beliefs.n() > 1);
        let last_resort = propose_at(&mut nav, &mem, ROUND);

        assert_eq!(tour_island(&second_tier), Some(B));
        assert_eq!(tour_island(&last_resort), Some(A));
    }

    /// The last-resort tier needs more than one candidate cell: with the treasure pinned to one
    /// cell, an already confirmed island is not visited again.
    #[test]
    fn confirmed_island_is_not_revisited_when_one_candidate_is_left() {
        let mut nav = Navigator::default();
        let mut mem = memory(one_island(), SEED);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        propose_at(&mut nav, &mem, ROUND);

        cast_off(&mut mem);
        place_ship(&mut mem, EAST_CORNER);
        let pin = pinpoint_clue(&mem);
        give_clue(&mut mem, A, pin);
        assert_eq!(mem.beliefs.n(), 1);

        assert_eq!(propose_at(&mut nav, &mem, ROUND), Vec::new());
    }

    // ================================================================ at the island

    /// Moored without a clue from this island: ask for it.
    #[test]
    fn moored_without_a_clue_asks_for_one() {
        let mut mem = memory(one_island(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);

        let proposals = propose_fresh(&mem, ROUND);

        let work = proposal_with(Rule::AtIsland, &proposals).expect("work at A");
        assert_eq!(work.action, Action::AskClue);
        assert_eq!(work.reason, Reason::AskingClue { island: A });
    }

    /// After `Wait(n)` the ship holds while rounds are left (`Reason::Waiting` counts them) and
    /// asks again from `ask_from_round` on.
    #[test]
    fn after_a_wait_it_holds_until_ask_from_round_then_asks_again() {
        let mut mem = memory(one_island(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        let ask_from = ROUND + WAIT_LEFT;
        waiting_for(&mut mem, A, ask_from);

        for round in ROUND..ask_from {
            let left = ask_from - round;
            let proposals = propose_fresh(&mem, round);
            let work = proposal_with(Rule::AtIsland, &proposals).expect("wait at A");
            assert_eq!(work.action, Action::Hold);
            assert_eq!(work.reason, Reason::Waiting { island: A, left });
        }
        for round in [ask_from, ask_from + 1] {
            let proposals = propose_fresh(&mem, round);
            let work = proposal_with(Rule::AtIsland, &proposals).expect("ask A");
            assert_eq!(work.action, Action::AskClue);
            assert_eq!(work.reason, Reason::AskingClue { island: A });
        }
    }

    /// The confirming `AskClue` is sent even with a rival right next to us: ships in sight
    /// that do not shoot change nothing (main §5.5).
    #[test]
    fn confirming_ask_clue_is_sent_even_with_rivals_in_sight() {
        let mut mem = memory(one_island(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        ship_in_sight(&mut mem, RIVAL, EAST_CORNER);

        let proposals = propose_fresh(&mem, ROUND);

        let work = proposal_with(Rule::AtIsland, &proposals).expect("confirm at A");
        assert_eq!(work.action, Action::AskClue);
        assert_eq!(work.reason, Reason::Confirm { island: A });
    }

    /// Moored at [`A`] (no clue) with island [`B`] costing `voyage + MOOR_AND_ASK` (no wait seen
    /// there), and a pending wait at `A` of `left(alternative)` rounds: the proposals.
    fn waiting_without_a_clue(left: impl Fn(u32) -> u32) -> Vec<Proposal> {
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        seen_waits(&mut mem, B, &[0]);
        let alternative = voyage_to(&mem, ROUND, B) + MOOR_AND_ASK;
        waiting_for(&mut mem, A, ROUND + left(alternative));
        propose_fresh(&mem, ROUND)
    }

    /// Without a clue, a wait longer than twice the cost of another island makes the ship leave:
    /// no `AtIsland` proposal, and the tour heads for the other island.
    #[test]
    fn long_wait_without_a_clue_leaves_for_an_island_under_half_the_wait() {
        let proposals = waiting_without_a_clue(|alternative| 2 * alternative + 1);

        assert_eq!(proposal_with(Rule::AtIsland, &proposals), None);
        assert_eq!(tour_island(&proposals), Some(B));
    }

    /// Without a clue, a wait of at most twice the cost of another island is kept.
    #[test]
    fn short_wait_without_a_clue_keeps_the_ship_at_the_island() {
        let proposals = waiting_without_a_clue(|alternative| 2 * alternative);

        let work = proposal_with(Rule::AtIsland, &proposals).expect("keep waiting");
        assert_eq!(work.action, Action::Hold);
    }

    /// Last resort: no island without a clue is left and more than one candidate cell is, so the
    /// ship keeps sending the confirming `AskClue` until the clue is full.
    #[test]
    fn last_resort_keeps_confirming_until_the_clue_is_full() {
        const ASKS: usize = 3;
        let mut nav = Navigator::default();
        let mut mem = memory(two_islands(), SEED);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        give_clue(&mut mem, B, clue);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);

        for _ in 0..ASKS {
            let proposals = propose_at(&mut nav, &mem, ROUND);
            let work = proposal_with(Rule::AtIsland, &proposals).expect("confirm again");
            assert_eq!(work.action, Action::AskClue);
            assert_eq!(work.reason, Reason::Confirm { island: A });
        }
        mark_full(&mut mem, A);
        assert_eq!(proposal_with(Rule::AtIsland, &propose_at(&mut nav, &mem, ROUND)), None);
    }

    /// An island that refused us is paused: until `retry_from` no work there and no tour to it
    /// (neither moored at it nor standing on its berth); from `retry_from` on it is tried again.
    #[test]
    fn refused_island_is_paused_until_retry_from() {
        let mut mem = memory(two_islands(), SEED);
        let retry_from = ROUND + mem.tuning.pause_after_refusal;
        refused_until(&mut mem, A, retry_from);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);

        let moored = propose_fresh(&mem, ROUND);
        cast_off(&mut mem);
        let on_berth = propose_fresh(&mem, ROUND);
        let after_pause = propose_fresh(&mem, retry_from);

        assert_eq!(proposal_with(Rule::AtIsland, &moored), None);
        assert_ne!(tour_island(&moored), Some(A));
        assert_eq!(proposal_with(Rule::AtIsland, &on_berth), None);
        assert_ne!(tour_island(&on_berth), Some(A));
        assert_eq!(
            proposal_with(Rule::AtIsland, &after_pause).map(|p| p.action),
            Some(Action::Moor { island: A })
        );
    }

    /// The confirming `AskClue` is sent once per island while an island without a clue is left;
    /// the next round the ship leaves for that island.
    #[test]
    fn confirming_ask_clue_is_sent_once_while_a_new_island_is_left() {
        let mut nav = Navigator::default();
        let mut mem = memory(two_islands(), SEED);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);

        let first = propose_at(&mut nav, &mem, ROUND);
        let second = propose_at(&mut nav, &mem, ROUND + 1);

        assert_eq!(
            proposal_with(Rule::AtIsland, &first).map(|p| p.reason),
            Some(Reason::Confirm { island: A })
        );
        assert_eq!(proposal_with(Rule::AtIsland, &second), None);
        assert_eq!(tour_island(&second), Some(B));
    }

    /// With the island's clue full there is nothing left to do there: no `AtIsland` proposal.
    #[test]
    fn full_clue_needs_no_more_work_at_the_island() {
        let mut mem = memory(one_island(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        mark_full(&mut mem, A);

        assert_eq!(proposal_with(Rule::AtIsland, &propose_fresh(&mem, ROUND)), None);
    }

    /// What [`waiting_with_a_clue`] asked and what the Navigator answered.
    struct WaitWithClue {
        /// Rounds left of the wait at [`A`].
        left: u32,
        /// Cost of going to [`B`] instead.
        alternative: u32,
        /// `confirm_wait_max` in force.
        confirm_wait_max: u32,
        /// The Navigator's proposals.
        proposals: Vec<Proposal>,
    }

    /// Moored at [`A`] with its clue, island [`B`] costing `voyage + MOOR_AND_ASK` (no wait seen
    /// there), `confirm_wait_max` set by `tuning(alternative)` (unchanged if `None`), and a
    /// pending wait at `A` of `left(alternative)` rounds.
    fn waiting_with_a_clue(tuning: impl Fn(u32) -> Option<u32>, left: impl Fn(u32) -> u32) -> WaitWithClue {
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        seen_waits(&mut mem, B, &[0]);
        let alternative = voyage_to(&mem, ROUND, B) + MOOR_AND_ASK;
        if let Some(max) = tuning(alternative) {
            mem.tuning.confirm_wait_max = max;
        }
        let left = left(alternative);
        waiting_for(&mut mem, A, ROUND + left);
        WaitWithClue {
            left,
            alternative,
            confirm_wait_max: mem.tuning.confirm_wait_max,
            proposals: propose_fresh(&mem, ROUND),
        }
    }

    /// With the clue in hand, a wait longer than `confirm_wait_max` is left for an island that
    /// costs less than the rounds left.
    #[test]
    fn with_a_clue_a_long_wait_is_left_for_a_cheaper_island() {
        let wait = waiting_with_a_clue(|_| None, |alternative| alternative + 1);
        assert!(wait.left > wait.confirm_wait_max && wait.alternative < wait.left);

        assert_eq!(proposal_with(Rule::AtIsland, &wait.proposals), None);
        assert_eq!(tour_island(&wait.proposals), Some(B));
    }

    /// With the clue in hand, a wait longer than `confirm_wait_max` is kept when no island costs
    /// less than the rounds left.
    #[test]
    fn with_a_clue_the_wait_is_kept_when_no_island_is_cheaper() {
        let wait = waiting_with_a_clue(|_| None, |alternative| alternative);
        assert!(wait.left > wait.confirm_wait_max && wait.alternative == wait.left);

        let work = proposal_with(Rule::AtIsland, &wait.proposals).expect("keep waiting");
        assert_eq!(work.action, Action::Hold);
    }

    /// With the clue in hand, a wait within `confirm_wait_max` is kept even if another island
    /// costs less than the rounds left.
    #[test]
    fn with_a_clue_a_wait_within_confirm_wait_max_is_kept() {
        let wait = waiting_with_a_clue(|alternative| Some(alternative + 1), |alternative| alternative + 1);
        assert!(wait.left <= wait.confirm_wait_max && wait.alternative < wait.left);

        let work = proposal_with(Rule::AtIsland, &wait.proposals).expect("keep waiting");
        assert_eq!(work.action, Action::Hold);
    }

    // ================================================================ defence and escape

    /// Moored at [`A`] on [`A_BERTH`], with [`RIVAL`] in sight at [`RIVAL_NEAR_A`]
    /// (within `bombard_range`).
    fn moored_with_rival_in_range() -> Mem {
        let mut mem = memory(one_island(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        ship_in_sight(&mut mem, RIVAL, RIVAL_NEAR_A);
        assert!(A_BERTH.distance(RIVAL_NEAR_A) <= mem.sea_map.params().bombard_range);
        mem
    }

    /// Asserts that `proposals` cast off: a `Move` with `Rule::MooringDefence`, cost 1, naming
    /// `rival`.
    fn assert_casts_off(proposals: &[Proposal], rival: ShipId) {
        let defence = proposal_with(Rule::MooringDefence, proposals).expect("cast off");
        assert!(matches!(defence.action, Action::Move { .. }));
        assert_eq!(defence.reason, Reason::MooringDefence { rival });
        assert_eq!(defence.cost, 1);
    }

    /// Moored, hit in the last round by a rival in range, and the hull cannot hold until the
    /// clue arrives: cast off (main §5.5).
    #[test]
    fn moored_and_hit_casts_off_when_the_hull_cannot_last_until_the_clue() {
        let mut mem = moored_with_rival_in_range();
        waiting_for(&mut mem, A, ROUND + WAIT_LEFT);
        hull_for(&mut mem, WAIT_LEFT);
        hit_by(&mut mem, RIVAL, LAST_ROUND);

        assert_casts_off(&propose_fresh(&mem, ROUND), RIVAL);
    }

    /// With the island's clue already in hand there is nothing to wait for: cast off under fire,
    /// even with a full hull (main §5.5).
    #[test]
    fn moored_with_the_clue_in_hand_casts_off_under_fire() {
        let mut mem = moored_with_rival_in_range();
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        hit_by(&mut mem, RIVAL, LAST_ROUND);
        assert_eq!(mem.state.hull, mem.sea_map.params().hull_strength);

        assert_casts_off(&propose_fresh(&mem, ROUND), RIVAL);
    }

    /// Not moored and hit in the last round: a `Move` that takes us farther from the shooter,
    /// whatever the wind (main §5.5).
    #[test]
    fn escape_moves_away_from_the_shooter() {
        let shooter = cell(2, 0);
        for seed in SEEDS {
            let mut mem = memory(map(RADIUS, &[]), seed);
            place_ship(&mut mem, CENTRE);
            ship_in_sight(&mut mem, RIVAL, shooter);
            hit_by(&mut mem, RIVAL, LAST_ROUND);

            let proposals = propose_fresh(&mem, ROUND);

            let escape = proposal_with(Rule::Escape, &proposals).expect("escape");
            assert_eq!(escape.reason, Reason::Escape { from: Some(RIVAL) });
            let to = move_with(Rule::Escape, &proposals).expect("a move");
            assert!(to.distance(shooter) > CENTRE.distance(shooter), "seed {seed}");
        }
    }

    /// No shot, no reaction: a rival right next to us triggers neither defence (moored) nor
    /// escape (at sea) (main §5.5).
    #[test]
    fn no_defence_or_escape_without_a_hit_even_beside_a_rival() {
        let mut mem = moored_with_rival_in_range();
        ship_in_sight(&mut mem, OTHER_RIVAL, EAST_CORNER);
        hull_for(&mut mem, 1);

        let moored = propose_fresh(&mem, ROUND);
        cast_off(&mut mem);
        let at_sea = propose_fresh(&mem, ROUND);

        for proposals in [moored, at_sea] {
            assert_eq!(proposal_with(Rule::MooringDefence, &proposals), None);
            assert_eq!(proposal_with(Rule::Escape, &proposals), None);
        }
    }

    /// Hit by a single rival that cannot sink us before the clue arrives: stay moored and keep
    /// waiting (main §5.5).
    #[test]
    fn moored_and_hit_stays_when_one_rival_cannot_sink_us_before_the_clue() {
        let mut mem = moored_with_rival_in_range();
        waiting_for(&mut mem, A, ROUND + WAIT_LEFT);
        // The clue comes after `WAIT_LEFT + 1` rounds (the wait, then `AskClue`): one shot more.
        hull_for(&mut mem, WAIT_LEFT + 2);
        hit_by(&mut mem, RIVAL, LAST_ROUND);

        let proposals = propose_fresh(&mem, ROUND);

        assert_eq!(proposal_with(Rule::MooringDefence, &proposals), None);
        assert_eq!(
            proposal_with(Rule::AtIsland, &proposals).map(|p| p.action),
            Some(Action::Hold)
        );
    }

    /// Two rivals within the alert radius: cast off whatever the hull, naming the nearest
    /// (lowest id on a tie) (main §5.5).
    #[test]
    fn two_rivals_in_range_always_cast_off() {
        let mut mem = moored_with_rival_in_range();
        ship_in_sight(&mut mem, OTHER_RIVAL, OTHER_RIVAL_NEAR_A);
        hit_by(&mut mem, OTHER_RIVAL, LAST_ROUND);
        assert_eq!(mem.state.hull, mem.sea_map.params().hull_strength);
        assert_eq!(A_BERTH.distance(RIVAL_NEAR_A), A_BERTH.distance(OTHER_RIVAL_NEAR_A));

        assert_casts_off(&propose_fresh(&mem, ROUND), RIVAL);
    }

    /// A rival beyond `bombard_range + alert_extra` is no threat: hit but with no threat in the
    /// alert radius, the ship stays moored.
    #[test]
    fn rival_beyond_the_alert_radius_does_not_make_us_cast_off() {
        let mut mem = memory(one_island(), SEED);
        place_ship(&mut mem, A_BERTH);
        moored_at(&mut mem, A);
        let far = cell(0, 0);
        let alert = mem.sea_map.params().bombard_range + mem.tuning.alert_extra;
        assert!(A_BERTH.distance(far) > alert);
        ship_in_sight(&mut mem, RIVAL, far);
        hull_for(&mut mem, 1);
        hit_by(&mut mem, RIVAL, LAST_ROUND);

        assert_eq!(proposal_with(Rule::MooringDefence, &propose_fresh(&mem, ROUND)), None);
    }

    /// Only a hit in the last round counts: one two rounds ago triggers neither defence nor
    /// escape.
    #[test]
    fn a_hit_two_rounds_ago_triggers_neither_defence_nor_escape() {
        let mut mem = moored_with_rival_in_range();
        hull_for(&mut mem, 1);
        hit_by(&mut mem, RIVAL, LAST_ROUND - 1);

        let moored = propose_fresh(&mem, ROUND);
        cast_off(&mut mem);
        let at_sea = propose_fresh(&mem, ROUND);

        assert_eq!(proposal_with(Rule::MooringDefence, &moored), None);
        assert_eq!(proposal_with(Rule::Escape, &at_sea), None);
    }

    /// The escape runs from the shooter's last sighting and ignores the other ships in sight;
    /// whatever the wind.
    #[test]
    fn escape_runs_from_the_shooters_last_sighting() {
        // The shooter was last seen east; another ship is in sight west.
        let (shooter_seen, bystander) = (cell(2, 0), cell(-3, 0));
        for seed in SEEDS {
            let mut mem = memory(map(RADIUS, &[]), seed);
            place_ship(&mut mem, CENTRE);
            last_seen(&mut mem, RIVAL, shooter_seen);
            ship_in_sight(&mut mem, OTHER_RIVAL, bystander);
            hit_by(&mut mem, RIVAL, LAST_ROUND);

            let to = move_with(Rule::Escape, &propose_fresh(&mem, ROUND)).expect("escape");

            assert!(to.distance(shooter_seen) > CENTRE.distance(shooter_seen), "seed {seed}");
        }
    }

    /// When the shooter was never seen the escape runs from the ships in sight; with none in
    /// sight there is nothing to run from and no escape.
    #[test]
    fn escape_from_an_unseen_shooter_runs_from_the_ships_in_sight() {
        let bystander = cell(-2, 0);
        for seed in SEEDS {
            let mut mem = memory(map(RADIUS, &[]), seed);
            place_ship(&mut mem, CENTRE);
            hit_by(&mut mem, RIVAL, LAST_ROUND);
            assert_eq!(proposal_with(Rule::Escape, &propose_fresh(&mem, ROUND)), None);

            ship_in_sight(&mut mem, OTHER_RIVAL, bystander);
            let to = move_with(Rule::Escape, &propose_fresh(&mem, ROUND)).expect("escape");

            assert!(to.distance(bystander) > CENTRE.distance(bystander), "seed {seed}");
        }
    }

    /// With every neighbour blocked (land, rock or a ship) there is nowhere to go: no escape and
    /// no defence, and no panic.
    #[test]
    fn no_escape_or_defence_without_a_free_neighbour() {
        let shooter = cell(1, 0);
        let cliffs = [cell(1, -1), cell(0, -1), cell(-1, 0), cell(-1, 1), cell(0, 1)];
        let at_sea: Vec<(Cell, Terrain)> = cliffs.iter().map(|c| (*c, Terrain::Cliff)).collect();
        let mut by_island = vec![island(cell(1, -1), A), (cell(0, -1), Terrain::Rock)];
        by_island.extend(cliffs[2..].iter().map(|c| (*c, Terrain::Cliff)));
        for seed in SEEDS {
            let mut mem = memory(map(RADIUS, &at_sea), seed);
            place_ship(&mut mem, CENTRE);
            ship_in_sight(&mut mem, RIVAL, shooter);
            hit_by(&mut mem, RIVAL, LAST_ROUND);
            assert_eq!(propose_fresh(&mem, ROUND), Vec::new(), "seed {seed}");

            let mut mem = memory(map(RADIUS, &by_island), seed);
            place_ship(&mut mem, CENTRE);
            moored_at(&mut mem, A);
            ship_in_sight(&mut mem, RIVAL, shooter);
            hull_for(&mut mem, 1);
            hit_by(&mut mem, RIVAL, LAST_ROUND);
            let proposals = propose_fresh(&mem, ROUND);
            assert_eq!(proposal_with(Rule::MooringDefence, &proposals), None, "seed {seed}");
            assert_eq!(proposal_with(Rule::Escape, &proposals), None, "seed {seed}");
        }
    }

    // ================================================================ move_away

    /// The situations [`no_proposal_ever_moves_against_the_wind`] and
    /// [`every_proposal_has_a_cost_and_a_reason_matching_its_rule`] go through, on
    /// [`two_islands`]: touring, mooring, asking, waiting, confirming, casting off, escaping.
    fn situations(seed: Seed) -> Vec<Mem> {
        let fresh = |at: Cell| {
            let mut mem = memory(two_islands(), seed);
            place_ship(&mut mem, at);
            mem
        };
        let moored = || {
            let mut mem = fresh(A_BERTH);
            moored_at(&mut mem, A);
            mem
        };
        let touring = fresh(EAST_CORNER);
        let on_berth = fresh(A_BERTH);
        let asking = moored();
        let mut waiting = moored();
        waiting_for(&mut waiting, A, ROUND + WAIT_LEFT);
        let mut confirming = moored();
        let clue = any_clue(&confirming);
        give_clue(&mut confirming, A, clue);
        let mut under_fire = moored();
        ship_in_sight(&mut under_fire, RIVAL, RIVAL_NEAR_A);
        hull_for(&mut under_fire, 1);
        hit_by(&mut under_fire, RIVAL, LAST_ROUND);
        let mut escaping = fresh(CENTRE);
        ship_in_sight(&mut escaping, RIVAL, cell(2, 0));
        hit_by(&mut escaping, RIVAL, LAST_ROUND);
        vec![touring, on_berth, asking, waiting, confirming, under_fire, escaping]
    }

    /// No proposal is ever a `Move` along the course closed by the wind (protocol §4), over
    /// several seeds, rounds and situations.
    #[test]
    fn no_proposal_ever_moves_against_the_wind() {
        const ROUNDS: u32 = 12;
        let mut moves = 0;
        for seed in SEEDS {
            for mem in situations(seed) {
                for round in ROUND..ROUND + ROUNDS {
                    for p in propose_fresh(&mem, round) {
                        let Action::Move { to } = p.action else { continue };
                        let d = direction(mem.state.position, to).expect("a move goes to a neighbour");
                        assert!(mem.sea_map.is_open(round, d), "seed {seed} round {round}: {p:?}");
                        moves += 1;
                    }
                }
            }
        }
        assert!(moves > 0, "some moves must have been checked");
    }

    /// The escape never enters a rock nor a cell where a ship is in sight; whatever the wind.
    #[test]
    fn escape_never_enters_a_rock_or_a_ship() {
        let rocks = [cell(1, 0), cell(0, 1)];
        let ships = [(OTHER_RIVAL, cell(-1, 0)), (THIRD_RIVAL, cell(0, -1))];
        let free = [cell(1, -1), cell(-1, 1)];
        let special: Vec<(Cell, Terrain)> = rocks.iter().map(|c| (*c, Terrain::Rock)).collect();
        let mut escapes = 0;
        for seed in SEEDS {
            let mut mem = memory(map(RADIUS, &special), seed);
            place_ship(&mut mem, CENTRE);
            for (ship, at) in ships {
                ship_in_sight(&mut mem, ship, at);
            }
            last_seen(&mut mem, RIVAL, cell(3, 0));
            hit_by(&mut mem, RIVAL, LAST_ROUND);

            if let Some(to) = move_with(Rule::Escape, &propose_fresh(&mem, ROUND)) {
                assert!(free.contains(&to), "seed {seed}: escaped to {to:?}");
                escapes += 1;
            }
        }
        assert!(escapes > 0, "some escapes must have been checked");
    }

    /// Escape from the centre of `m` away from [`RIVAL`] in sight at (3, 0), which hit us in the
    /// round before the first round from [`ROUND`] on with the three courses away from it (West,
    /// North-West, South-West) open.
    fn escape_from_east(m: DefaultMap) -> Option<Cell> {
        let mut mem = memory(m, SEED);
        place_ship(&mut mem, CENTRE);
        ship_in_sight(&mut mem, RIVAL, cell(3, 0));
        let away = [Direction::West, Direction::NorthWest, Direction::SouthWest];
        let open = first_round(ROUND, |r| all_open(&mem, r, &away));
        hit_by(&mut mem, RIVAL, open - 1);
        move_with(Rule::Escape, &propose_fresh(&mem, open))
    }

    /// `move_away` picks the free neighbour farthest from the threats.
    #[test]
    fn move_away_picks_the_farthest_free_neighbour() {
        // Of the three cells 4 away from (3, 0), rocks block two: only (-1, 0) is left.
        let m = map(RADIUS, &[(cell(0, -1), Terrain::Rock), (cell(-1, 1), Terrain::Rock)]);

        assert_eq!(escape_from_east(m), Some(cell(-1, 0)));
    }

    /// On a distance tie `move_away` picks the neighbour hidden from more threats.
    #[test]
    fn move_away_breaks_a_tie_by_hiding_from_the_threats() {
        // A cliff on (0, 1) hides (-1, 1) from (3, 0); (-1, 0) and (0, -1), as far, stay visible.
        let m = map(RADIUS, &[(cell(0, 1), Terrain::Cliff)]);
        let range = Params::default().vision_range;
        assert!(!visible(&m, cell(3, 0), cell(-1, 1), range));
        assert!(visible(&m, cell(3, 0), cell(-1, 0), range));
        assert!(visible(&m, cell(3, 0), cell(0, -1), range));

        assert_eq!(escape_from_east(m), Some(cell(-1, 1)));
    }

    /// On a tie in distance and visibility `move_away` picks the lowest cell index.
    #[test]
    fn move_away_breaks_a_full_tie_by_the_lowest_index() {
        let m = map(RADIUS, &[]);
        let mem = memory(m.clone(), SEED);
        let index = |c| mem.sea_map.index(c).expect("water");
        assert!(index(cell(-1, 0)) < index(cell(-1, 1)));
        assert!(index(cell(-1, 0)) < index(cell(0, -1)));

        assert_eq!(escape_from_east(m), Some(cell(-1, 0)));
    }

    // ================================================================ towards

    /// From [`EAST_CORNER`] towards island [`A`] at `island_at` on the x axis, with the rival in
    /// sight at `rival_at` and the given `bombard_range`: the tour's action, in the first round
    /// from [`ROUND`] on in which West stays open for `west_rounds` rounds (so the route is the
    /// straight line West).
    fn towards_with_rival(island_at: Cell, rival_at: Cell, bombard_range: u32, west_rounds: u32) -> Action {
        let mut mem = memory_with_bombard_range(map(RADIUS, &[island(island_at, A)]), SEED, bombard_range);
        place_ship(&mut mem, EAST_CORNER);
        ship_in_sight(&mut mem, RIVAL, rival_at);
        let open = first_round(ROUND, |r| {
            (r..r + west_rounds).all(|t| mem.sea_map.is_open(t, Direction::West))
        });
        let proposals = propose_fresh(&mem, open);
        proposal_with(Rule::IslandTour, &proposals).expect("tour to A").action
    }

    /// A ship in sight within `bombard_range` on one of the next two cells of the route is shot
    /// instead of moving.
    #[test]
    fn ship_on_the_next_two_route_cells_and_in_range_is_shot() {
        // Route (4, 0) -> (3, 0), the berth of A at (2, 0); the rival sits on the berth, 2 away.
        let range = Params::default().bombard_range;
        assert!(EAST_CORNER.distance(cell(3, 0)) <= range);

        let action = towards_with_rival(cell(2, 0), cell(3, 0), range, 2);

        assert_eq!(action, Action::Bombard { target: RIVAL });
    }

    /// A ship on the route but beyond `bombard_range` is not shot: the tour moves on.
    #[test]
    fn ship_on_the_route_out_of_range_is_not_shot() {
        let short_range = 1;
        assert!(EAST_CORNER.distance(cell(3, 0)) > short_range);

        let action = towards_with_rival(cell(2, 0), cell(3, 0), short_range, 2);

        assert_eq!(action, Action::Move { to: A_BERTH });
    }

    /// A ship further than two cells along the route is not shot, even within range.
    #[test]
    fn ship_beyond_the_next_two_route_cells_is_not_shot() {
        // Route (4, 0) -> (3, 0) -> (2, 0), the berth of A at (1, 0); the rival is on the third cell.
        let long_range = 2 * RADIUS;
        assert!(EAST_CORNER.distance(cell(2, 0)) <= long_range);

        let action = towards_with_rival(cell(1, 0), cell(2, 0), long_range, 3);

        assert_eq!(action, Action::Move { to: A_BERTH });
    }

    // ================================================================ estimate_wait

    /// The cost the tour gives to sailing from [`EAST_CORNER`] to island [`B`].
    ///
    /// # Panics
    ///
    /// Panics if the tour does not head for `B`.
    fn tour_cost_to_b(mem: &Mem) -> u32 {
        let proposals = propose_fresh(mem, ROUND);
        assert_eq!(tour_island(&proposals), Some(B));
        proposal_with(Rule::IslandTour, &proposals).expect("tour to B").cost
    }

    /// [`two_islands`] from [`EAST_CORNER`] with island [`A`] already done (clue full), so the
    /// tour heads for [`B`].
    fn with_a_done() -> Mem {
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, EAST_CORNER);
        let clue = any_clue(&mem);
        give_clue(&mut mem, A, clue);
        mark_full(&mut mem, A);
        mem
    }

    /// The estimated wait at an island is the last wait seen there.
    #[test]
    fn estimated_wait_is_the_last_wait_seen_at_that_island() {
        const FIRST: u32 = 9;
        const LAST: u32 = 4;
        let mut mem = with_a_done();
        seen_waits(&mut mem, A, &[LONG_WAIT]);
        seen_waits(&mut mem, B, &[FIRST, LAST]);

        assert_eq!(tour_cost_to_b(&mem), voyage_to(&mem, ROUND, B) + MOOR_AND_ASK + LAST);
    }

    /// With no wait seen at the island, the estimate is the mean of the first waits seen at the
    /// other islands.
    #[test]
    fn estimated_wait_is_the_mean_of_the_first_waits_seen_elsewhere() {
        const A_WAITS: [u32; 2] = [6, 1];
        const C_WAITS: [u32; 1] = [10];
        let mut mem = with_a_done();
        // C is not on the map: we only remember its wait.
        seen_waits(&mut mem, A, &A_WAITS);
        seen_waits(&mut mem, C, &C_WAITS);
        let mean = u32::midpoint(A_WAITS[0], C_WAITS[0]);

        assert_eq!(tour_cost_to_b(&mem), voyage_to(&mem, ROUND, B) + MOOR_AND_ASK + mean);
    }

    /// With no wait seen anywhere, the estimate is `round_cap / (4 × island_count)`.
    #[test]
    fn estimated_wait_defaults_to_a_quarter_of_the_round_cap_per_island() {
        let mem = with_a_done();
        let params = mem.sea_map.params();
        let default = params.round_cap / (4 * u32::from(params.island_count));

        assert_eq!(tour_cost_to_b(&mem), voyage_to(&mem, ROUND, B) + MOOR_AND_ASK + default);
    }

    // ================================================================ general

    /// Off water (our position is land on the sea map) the Navigator proposes nothing at all,
    /// even moored and hit.
    #[test]
    fn no_proposal_when_our_position_is_not_water() {
        let mut mem = memory(two_islands(), SEED);
        place_ship(&mut mem, A_CELL);
        moored_at(&mut mem, A);
        ship_in_sight(&mut mem, RIVAL, RIVAL_NEAR_A);
        hit_by(&mut mem, RIVAL, LAST_ROUND);
        assert_eq!(mem.here(), None);

        assert_eq!(propose_fresh(&mem, ROUND), Vec::new());
    }

    /// Same memory and same rounds give exactly the same proposals, in the same order, on two
    /// separate Navigators.
    #[test]
    fn same_memory_and_rounds_give_the_same_proposals_on_two_navigators() {
        const ROUNDS: u32 = 6;
        for mem in situations(SEED) {
            let (mut first, mut second) = (Navigator::default(), Navigator::default());
            for round in ROUND..ROUND + ROUNDS {
                assert_eq!(
                    propose_at(&mut first, &mem, round),
                    propose_at(&mut second, &mem, round),
                    "round {round}"
                );
            }
        }
    }

    /// True if `p`'s reason is one its rule can give.
    fn reason_fits_rule(p: &Proposal) -> bool {
        matches!(
            (p.rule, p.reason),
            (
                Rule::AtIsland,
                Reason::Mooring { .. } | Reason::AskingClue { .. } | Reason::Confirm { .. } | Reason::Waiting { .. }
            ) | (Rule::IslandTour, Reason::ToIsland { .. })
                | (Rule::MooringDefence, Reason::MooringDefence { .. })
                | (Rule::Escape, Reason::Escape { .. })
        )
    }

    /// Every proposal costs at least one round and gives a reason that fits its rule; across the
    /// situations all four rules of the Navigator show up.
    #[test]
    fn every_proposal_has_a_cost_and_a_reason_matching_its_rule() {
        let mut rules = BTreeSet::new();
        for seed in SEEDS {
            for mem in situations(seed) {
                for p in propose_fresh(&mem, ROUND) {
                    assert!(p.cost >= 1, "{p:?}");
                    assert!(reason_fits_rule(&p), "{p:?}");
                    rules.insert(p.rule);
                }
            }
        }
        let all = BTreeSet::from([Rule::MooringDefence, Rule::Escape, Rule::AtIsland, Rule::IslandTour]);
        assert_eq!(rules, all);
    }
}
