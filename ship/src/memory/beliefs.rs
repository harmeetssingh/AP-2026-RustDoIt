//! What the ship believes about the treasure: the clues it has received and
//! the cells where the treasure can still be.

use std::collections::{BTreeMap, BTreeSet};

use common::clues::Clue;
use common::geometry::Map;
use common::shared::{IslandId, Round, ShipId};

use super::sea_map::{Ci, SeaMap};

/// Where a clue that did not come from an island came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClueSource {
    /// A letter sent by a ship in a given round.
    Letter(ShipId, Round),
    /// Loot taken from a sunk ship.
    Loot(ShipId),
}

/// The clues received so far and the candidate cells `T` for the treasure.
///
/// Candidates only shrink: no method ever adds a cell to `T`.
pub struct Beliefs {
    t: Vec<Ci>,
    island_clues: BTreeMap<IslandId, Vec<Clue>>,
    full_clues: BTreeSet<IslandId>,
    externals: Vec<(ClueSource, Clue)>,
}

impl Beliefs {
    /// Starts with every cell in `adm` as a candidate and no clues.
    ///
    /// `adm` should be sorted, as [`Beliefs::contains`] searches it by bisection.
    #[must_use]
    pub fn new(adm: &[Ci]) -> Self {
        Self {
            t: adm.to_vec(),
            island_clues: BTreeMap::new(),
            full_clues: BTreeSet::new(),
            externals: Vec::new(),
        }
    }

    /// The candidate cells, in the order given to [`Beliefs::new`].
    #[must_use]
    pub fn candidates(&self) -> &[Ci] {
        &self.t
    }

    /// How many candidate cells are left.
    #[must_use]
    pub fn n(&self) -> usize {
        self.t.len()
    }

    /// The candidate cell if exactly one is left, otherwise `None`.
    #[must_use]
    pub fn single(&self) -> Option<Ci> {
        match self.t.as_slice() {
            [c] => Some(*c),
            _ => None,
        }
    }

    /// Whether `i` is still a candidate.
    #[must_use]
    pub fn contains(&self, i: Ci) -> bool {
        self.t.binary_search(&i).is_ok()
    }

    /// Stores `clue` for `island` and keeps only the candidates that satisfy it.
    ///
    /// Returns `false` and leaves the candidates unchanged if no candidate
    /// satisfies the clue; the clue is stored either way.
    pub fn add_island_clue<T: Map>(&mut self, sea_map: &SeaMap<T>, island: IslandId, clue: Clue) -> bool {
        self.island_clues.entry(island).or_default().push(clue);
        let restricted: Vec<Ci> = self
            .t
            .iter()
            .copied()
            .filter(|i| sea_map.cell(*i).is_some_and(|c| clue.holds(c)))
            .collect();
        if restricted.is_empty() {
            return false;
        }
        self.t = restricted;
        true
    }

    /// Removes `i` from the candidates; does nothing if it is not one.
    pub fn exclude(&mut self, i: Ci) {
        self.t.retain(|c| *c != i);
    }

    /// Records that `island` has given its full clue.
    pub fn mark_full(&mut self, island: IslandId) {
        self.full_clues.insert(island);
    }

    /// Whether at least one clue from `island` has been stored.
    #[must_use]
    pub fn has_clue(&self, island: IslandId) -> bool {
        self.island_clues.get(&island).is_some_and(|v| !v.is_empty())
    }

    /// Whether `island` was marked with [`Beliefs::mark_full`].
    #[must_use]
    pub fn is_full(&self, island: IslandId) -> bool {
        self.full_clues.contains(&island)
    }

    /// The clues from `island` in arrival order; empty if there are none.
    #[must_use]
    pub fn clues(&self, island: IslandId) -> &[Clue] {
        self.island_clues.get(&island).map_or(&[], Vec::as_slice)
    }

    /// Stores a letter or loot clue with its source; the candidates are not changed.
    pub fn record_external(&mut self, source: ClueSource, clue: Clue) {
        self.externals.push((source, clue));
    }

    /// The letter and loot clues in arrival order.
    #[must_use]
    pub fn externals(&self) -> &[(ClueSource, Clue)] {
        &self.externals
    }
}

#[cfg(test)]
mod tests {
    use common::geometry::{DefaultMap, Terrain};
    use common::shared::Params;

    use super::*;
    use crate::test_utils::{cell, map};

    const ISLAND: IslandId = IslandId(0);

    fn setup() -> (SeaMap<DefaultMap>, Beliefs) {
        let m = map(4, &[(cell(0, 0), Terrain::Island(ISLAND))]);
        let sea = SeaMap::new(m, Params::default(), ShipId(0), Vec::new(), 7);
        let beliefs = Beliefs::new(sea.admissible());
        (sea, beliefs)
    }

    fn impossible() -> Clue {
        Clue::Within {
            centre: cell(100, 100),
            radius: 0,
        }
    }

    #[test]
    fn true_clues_keep_treasure_and_never_grow_n() {
        let (sea, mut b) = setup();
        let treasure = b.candidates()[0];
        let at = sea.cell(treasure).unwrap();
        let clues = [
            Clue::Within {
                centre: cell(0, 0),
                radius: at.distance(cell(0, 0)),
            },
            Clue::Within { centre: at, radius: 1 },
            Clue::Within { centre: at, radius: 0 },
        ];
        for clue in clues {
            let before = b.n();
            assert!(b.add_island_clue(&sea, ISLAND, clue));
            assert!(b.contains(treasure));
            assert!(b.n() <= before);
        }
    }

    #[test]
    fn exclude_removes_exactly_one_candidate() {
        let (_, mut b) = setup();
        let i = b.candidates()[0];
        let before = b.n();
        b.exclude(i);
        assert_eq!(b.n(), before - 1);
        assert!(!b.contains(i));
    }

    #[test]
    fn impossible_clue_is_rejected_and_keeps_candidates() {
        let (sea, mut b) = setup();
        let before = b.candidates().to_vec();
        assert!(!b.add_island_clue(&sea, ISLAND, impossible()));
        assert_eq!(b.candidates(), before.as_slice());
    }

    #[test]
    fn mark_full_and_has_clue_track_each_island() {
        let (sea, mut b) = setup();
        let other = IslandId(1);
        assert!(!b.has_clue(ISLAND));
        b.mark_full(ISLAND);
        assert!(b.is_full(ISLAND));
        assert!(!b.is_full(other));
        b.add_island_clue(
            &sea,
            ISLAND,
            Clue::Within {
                centre: cell(0, 0),
                radius: 4,
            },
        );
        assert!(b.has_clue(ISLAND));
    }

    #[test]
    fn external_clue_does_not_change_candidates() {
        let (_, mut b) = setup();
        let before = b.candidates().to_vec();
        b.record_external(ClueSource::Letter(ShipId(1), 3), impossible());
        assert_eq!(b.candidates(), before.as_slice());
        assert_eq!(b.externals().len(), 1);
    }
}
