//! Routes in time with the wind.
//!
//! [`arrivals`] finds the earliest round each water cell can be reached from a
//! start cell. It searches one round at a time: in each round the wind closes
//! exactly one direction, and every active cell tries its open neighbours.
//! Waiting is allowed, so a reached cell stays active and is tried again in
//! later rounds, as long as it still has an unreached neighbour. The result
//! keeps a parent link per cell, so routes can be walked back to the start.

use std::collections::BTreeSet;

use common::geometry::Map;
use common::shared::Round;

use common::messages::messages::info_types::Action;

use crate::memory::sea_map::{Ci, DIRECTIONS, SeaMap};

/// What to do this round to follow a route
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Move to this neighbour now
    Go(Ci),
    /// Hold: the route leaves the start in a later round
    Wait,
    /// The goal is the start cell
    Arrived,
}

/// Earliest arrival times and parent links from one start cell and round
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrivals {
    from: Ci,
    round0: Round,
    /// Rounds after `round0` to reach each cell, `None` if not reached
    time: Vec<Option<u32>>,
    /// For each reached cell: the cell it was entered from, and the round
    /// offset of that move
    parent: Vec<Option<(Ci, u32)>>,
}

/// Searches the earliest arrival at every water cell, starting at `from` in
/// round `round0`.
///
/// - The search runs one round at a time, for at most `horizon` rounds; cells
///   not reached by then have no time.
/// - In each round a move is only allowed along a course the wind leaves open.
/// - Waiting is allowed: a reached cell stays active while it has an unreached
///   neighbour, so it can move later when the wind turns.
/// - `forbidden` cells cannot be entered on the first move (round 0) only.
/// - Rock cells are entered only if `rocks_ok`.
///
/// The start has time 0. Every other reached cell has time `t + 1`, where `t`
/// is the round offset of the move that first entered it.
#[must_use]
pub fn arrivals<T: Map>(
    sea_map: &SeaMap<T>,
    from: Ci,
    round0: Round,
    horizon: u32,
    forbidden: &BTreeSet<Ci>,
    rocks_ok: bool,
) -> Arrivals {
    let n = sea_map.water_count();
    let mut time: Vec<Option<u32>> = vec![None; n];
    let mut parent: Vec<Option<(Ci, u32)>> = vec![None; n];
    if let Some(t) = time.get_mut(from) {
        *t = Some(0);
    }
    let free =
        |time: &[Option<u32>], v: Ci| time.get(v).copied().flatten().is_none() && (rocks_ok || !sea_map.is_rock(v));
    // keep cells that can still expand
    let mut active = vec![from];
    let mut reached = 1;
    for t in 0..horizon {
        if reached >= n || active.is_empty() {
            break;
        }
        let open_courses = sea_map.open_courses(round0.saturating_add(t));
        let mut fresh = Vec::new();
        for &c in &active {
            for (d, is_open) in DIRECTIONS.into_iter().zip(open_courses) {
                let Some(v) = sea_map.neighbour(c, d).filter(|_| is_open) else {
                    continue;
                };
                if !free(&time, v) || (t == 0 && forbidden.contains(&v)) {
                    continue;
                }
                if let (Some(tv), Some(pv)) = (time.get_mut(v), parent.get_mut(v)) {
                    *tv = Some(t + 1);
                    *pv = Some((c, t));
                    fresh.push(v);
                }
            }
        }
        reached += fresh.len();
        active.extend(fresh);
        active.retain(|&c| {
            DIRECTIONS
                .into_iter()
                .any(|d| sea_map.neighbour(c, d).is_some_and(|v| free(&time, v)))
        });
    }
    Arrivals {
        from,
        round0,
        time,
        parent,
    }
}

impl Step {
    /// The action for this step: `Move` for `Go`, `Hold` for `Wait`, `None`
    /// for `Arrived` or if the cell index is out of range
    #[must_use]
    pub fn action<T: Map>(self, sea_map: &SeaMap<T>) -> Option<Action> {
        match self {
            Step::Go(v) => sea_map.cell(v).map(|to| Action::Move { to }),
            Step::Wait => Some(Action::Hold),
            Step::Arrived => None,
        }
    }
}

impl Arrivals {
    /// The start cell of the search
    #[must_use]
    pub fn start(&self) -> Ci {
        self.from
    }

    /// The round the search starts in
    #[must_use]
    pub fn round0(&self) -> Round {
        self.round0
    }

    /// Rounds needed to reach `a`; `Some(0)` for the start, `None` if not
    /// reached
    #[must_use]
    pub fn time(&self, a: Ci) -> Option<u32> {
        self.time.get(a).copied().flatten()
    }

    /// What to do now to reach `a` as early as possible.
    ///
    /// Walks the parents back from `a` to the link that leaves the start:
    /// `Go` if that move is made in round 0, `Wait` if it is made later.
    /// `Arrived` if `a` is the start, `None` if `a` was not reached.
    #[must_use]
    pub fn first_step(&self, a: Ci) -> Option<Step> {
        if a == self.from {
            return Some(Step::Arrived);
        }
        let (v, t) = self.first_link(a)?;
        Some(if t == 0 { Step::Go(v) } else { Step::Wait })
    }

    /// The first `n` cells of the route to `a`, in sailing order, without the
    /// start; empty if `a` is the start or was not reached
    #[must_use]
    pub fn route_start(&self, a: Ci, n: usize) -> Vec<Ci> {
        let mut cells = Vec::new();
        let mut cur = a;
        for _ in 0..self.parent.len() {
            if cur == self.from {
                break;
            }
            cells.push(cur);
            match self.parent.get(cur).copied().flatten() {
                Some((p, _)) => cur = p,
                None => return Vec::new(),
            }
        }
        cells.reverse();
        cells.truncate(n);
        cells
    }

    /// The first cell of the route to `a` and the round offset of the move
    /// into it, found by walking the parents back
    fn first_link(&self, a: Ci) -> Option<(Ci, u32)> {
        let mut cur = a;
        for _ in 0..self.parent.len() {
            let (p, t) = self.parent.get(cur).copied().flatten()?;
            if p == self.from {
                return Some((cur, t));
            }
            cur = p;
        }
        None
    }

    /// The reached cell of `set` with the lowest time, and that time; on a
    /// tie the lowest index wins; `None` if no cell of `set` was reached
    #[must_use]
    pub fn nearest(&self, set: &[Ci]) -> Option<(Ci, u32)> {
        set.iter()
            .filter_map(|c| self.time(*c).map(|t| (*c, t)))
            .min_by_key(|(c, t)| (*t, *c))
    }
}

#[cfg(test)]
mod tests {
    use common::geometry::{Cell, DefaultMap, Terrain};
    use common::shared::{Params, ShipId};

    use super::*;
    use crate::test_utils::{cell, map};

    const HORIZON: u32 = 200;

    fn sea(m: DefaultMap, seed: u64) -> SeaMap<DefaultMap> {
        SeaMap::new(m, Params::default(), ShipId(0), Vec::new(), seed)
    }

    fn start(s: &SeaMap<DefaultMap>) -> Ci {
        s.index(s.start()).unwrap()
    }

    fn search(s: &SeaMap<DefaultMap>, from: Ci, round0: Round) -> Arrivals {
        arrivals(s, from, round0, HORIZON, &BTreeSet::new(), true)
    }

    /// True if `v` is the neighbour of `c` along a course open in `round`
    fn open_move(s: &SeaMap<DefaultMap>, c: Ci, v: Ci, round: Round) -> bool {
        DIRECTIONS
            .into_iter()
            .zip(s.open_courses(round))
            .any(|(d, open)| open && s.neighbour(c, d) == Some(v))
    }

    #[test]
    fn first_step_from_start_is_arrived() {
        let s = sea(map(3, &[]), 7);
        let a = search(&s, start(&s), 0);
        assert_eq!(a.first_step(start(&s)), Some(Step::Arrived));
        assert_eq!(a.time(start(&s)), Some(0));
    }

    #[test]
    fn route_steps_follow_open_water_neighbours() {
        let s = sea(map(4, &[(cell(0, 0), Terrain::Cliff), (cell(1, 1), Terrain::Rock)]), 3);
        let a = search(&s, start(&s), 5);
        for v in 0..s.water_count() {
            let Some((p, t)) = a.parent[v] else { continue };
            assert!(open_move(&s, p, v, 5 + t), "{p} -> {v} at offset {t}");
            assert!(a.time(p).unwrap() <= t);
            assert_eq!(a.time(v), Some(t + 1));
        }
    }

    #[test]
    fn following_first_step_arrives_in_time() {
        let m = map(4, &[(cell(0, 0), Terrain::Cliff), (cell(-1, 2), Terrain::Cliff)]);
        for seed in [1, 7, 42, 1234] {
            let s = sea(m.clone(), seed);
            for goal in [cell(-4, 0), cell(0, 4), cell(2, -3), cell(-2, -1)] {
                let goal = s.index(goal).unwrap();
                let expected = search(&s, start(&s), 0).time(goal).unwrap();
                let (mut at, mut round) = (start(&s), 0);
                while let Some(step) = search(&s, at, round).first_step(goal) {
                    match step {
                        Step::Arrived => break,
                        Step::Wait => {}
                        Step::Go(v) => {
                            assert!(open_move(&s, at, v, round));
                            at = v;
                        }
                    }
                    round += 1;
                }
                assert_eq!(at, goal);
                assert_eq!(round, expected, "seed {seed}");
            }
        }
    }

    #[test]
    fn cell_walled_by_cliffs_has_no_time() {
        let walled = cell(1, 0);
        let walls: Vec<(Cell, Terrain)> = walled.neighbours().into_iter().map(|c| (c, Terrain::Cliff)).collect();
        let s = sea(map(4, &walls), 7);
        let a = search(&s, start(&s), 0);
        assert_eq!(a.time(s.index(walled).unwrap()), None);
        assert_eq!(a.first_step(s.index(walled).unwrap()), None);
    }

    #[test]
    fn forbidden_blocks_only_the_first_move() {
        let s = sea(map(4, &[]), 7);
        let from = s.index(cell(0, 0)).unwrap();
        let next: Vec<Ci> = (0..s.water_count()).filter(|&v| open_move(&s, from, v, 0)).collect();
        let (blocked, other) = (next[0], next[1]);

        let free = search(&s, from, 0);
        assert_eq!(free.first_step(blocked), Some(Step::Go(blocked)));

        let a = arrivals(&s, from, 0, HORIZON, &BTreeSet::from([blocked]), true);
        assert_ne!(a.first_step(blocked), Some(Step::Go(blocked)));
        assert!(a.time(blocked).unwrap() >= 2, "reached later");
        assert_eq!(a.time(other), Some(1));
    }

    #[test]
    fn rocks_are_avoided_unless_rocks_ok() {
        let rock = cell(0, 0);
        let s = sea(map(3, &[(rock, Terrain::Rock)]), 7);
        let r = s.index(rock).unwrap();
        let safe = arrivals(&s, start(&s), 0, HORIZON, &BTreeSet::new(), false);
        assert_eq!(safe.time(r), None);
        assert!(safe.parent.iter().flatten().all(|&(p, _)| p != r));
        assert!(search(&s, start(&s), 0).time(r).is_some());
    }

    #[test]
    fn nearest_picks_lowest_time_then_lowest_index() {
        let a = Arrivals {
            from: 0,
            round0: 0,
            time: vec![Some(0), Some(3), Some(1), Some(1), None],
            parent: vec![None; 5],
        };
        assert_eq!(a.nearest(&[1, 3, 2, 4]), Some((2, 1)));
        assert_eq!(a.nearest(&[1, 4]), Some((1, 3)));
        assert_eq!(a.nearest(&[4]), None);
    }

    #[test]
    fn route_start_gives_first_cells_in_order() {
        let s = sea(map(4, &[(cell(0, 0), Terrain::Cliff)]), 7);
        let a = search(&s, start(&s), 0);
        let goal = s.index(cell(-4, 0)).unwrap();
        let full = a.route_start(goal, usize::MAX);

        assert_eq!(full.last(), Some(&goal));
        let mut prev = start(&s);
        for &c in &full {
            assert_eq!(a.parent[c].map(|(p, _)| p), Some(prev));
            prev = c;
        }
        assert_eq!(a.route_start(goal, 2), full[..2]);
        assert_eq!(a.route_start(start(&s), 3), Vec::<Ci>::new());
    }
}
