//! The sea map: everything about the map that never changes, computed once
//! at `Welcome` so the rest of the ship can look it up cheaply.

use std::collections::BTreeMap;

use common::geometry::{Cell, Direction, Map, Terrain};
use common::shared::{IslandId, Params, Round, Seed, ShipId};
use common::wind::wind_at;

/// Dense index of a water cell, used to address the per-cell tables below
pub type Ci = usize;

/// The six directions, counter-clockwise from East.
///
/// The position of a direction here is its column in the neighbour table,
/// and opposite directions are three positions apart.
pub const DIRECTIONS: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

/// The direction that leads from `from` to `a`, or `None` if they are not
/// adjacent
#[must_use]
pub fn direction(from: Cell, a: Cell) -> Option<Direction> {
    DIRECTIONS.into_iter().find(|&d| from.neighbour(d) == a)
}

/// The static facts about the map and the game, as seen by our ship.
///
/// Per-cell data lives in vectors indexed by [`Ci`], which only covers water
/// cells: land is never sailed on, so it gets no index.
pub struct SeaMap<T: Map> {
    map: T,
    params: Params,
    me: ShipId,
    roster: Vec<ShipId>,
    wind_seed: Seed,
    start: Cell,
    /// `Ci` -> cell
    cells: Vec<Cell>,
    /// cell -> `Ci`, water only
    index: BTreeMap<Cell, Ci>,
    /// Water neighbours of each cell, in `DIRECTIONS` order
    neighbours: Vec<[Option<Ci>; 6]>,
    /// Whether each cell is a rock
    rock: Vec<bool>,
    islands: Vec<IslandId>,
    /// Water cells next to each island
    berths: BTreeMap<IslandId, Vec<Ci>>,
    /// Islands next to each cell, sorted
    islands_beside: Vec<Vec<IslandId>>,
    admissible: Vec<Ci>,
}

impl<T: Map> SeaMap<T> {
    /// Builds the sea map from the `Welcome` data.
    ///
    /// If `me` is not a valid ship id (0 to 5), the start is the centre.
    #[must_use]
    pub fn new(map: T, params: Params, me: ShipId, roster: Vec<ShipId>, wind_seed: Seed) -> Self {
        let corners = map.corners();
        let start = corners.get(usize::from(me.0)).copied().unwrap_or(Cell { q: 0, r: 0 });

        // Number the water cells, in the map's order
        let cells: Vec<Cell> = map.water_cells().collect();
        let mut index = BTreeMap::new();
        for (i, &c) in cells.iter().enumerate() {
            index.insert(c, i);
        }

        // Neighbour table and rock flags, so moves are a lookup
        let mut neighbours = Vec::new();
        let mut rock = Vec::new();
        for &c in &cells {
            let mut row = [None; 6];
            for (k, &d) in DIRECTIONS.iter().enumerate() {
                row[k] = index.get(&c.neighbour(d)).copied();
            }
            neighbours.push(row);
            rock.push(map.terrain(c) == Some(Terrain::Rock));
        }

        // Every island id on the map, once, sorted
        let mut islands = Vec::new();
        for c in (Cell { q: 0, r: 0 }).disc(map.radius()) {
            if let Some(Terrain::Island(id)) = map.terrain(c)
                && !islands.contains(&id)
            {
                islands.push(id);
            }
        }
        islands.sort();

        // For each water cell: which islands it touches (berths) and whether
        // the treasure could be hidden there (admissible)
        let mut berths: BTreeMap<IslandId, Vec<Ci>> = BTreeMap::new();
        let mut islands_beside = Vec::new();
        let mut admissible = Vec::new();

        for (i, &c) in cells.iter().enumerate() {
            let mut beside = Vec::new();
            let mut touches_land = false;

            for n in c.neighbours() {
                let Some(t) = map.terrain(n) else { continue };
                if t.is_land() {
                    touches_land = true;
                }
                if let Terrain::Island(id) = t
                    && !beside.contains(&id)
                {
                    beside.push(id);
                    berths.entry(id).or_default().push(i);
                }
            }
            beside.sort();
            islands_beside.push(beside);

            // Ships start on the corners, so treasure is never placed on or
            // next to one
            let mut near_corner = false;
            for corner in &corners {
                if corner.distance(c) <= 1 {
                    near_corner = true;
                }
            }

            // The treasure sits on clear water away from the coast
            if map.terrain(c) == Some(Terrain::Clear) && !touches_land && !near_corner {
                admissible.push(i);
            }
        }

        Self {
            map,
            params,
            me,
            roster,
            wind_seed,
            start,
            cells,
            index,
            neighbours,
            rock,
            islands,
            berths,
            islands_beside,
            admissible,
        }
    }

    /// The map as received
    #[must_use]
    pub fn map(&self) -> &T {
        &self.map
    }

    /// The game parameters
    #[must_use]
    pub fn params(&self) -> &Params {
        &self.params
    }

    /// Our ship's id
    #[must_use]
    pub fn me(&self) -> ShipId {
        self.me
    }

    /// Every ship in the game, us included
    #[must_use]
    pub fn roster(&self) -> &[ShipId] {
        &self.roster
    }

    /// Our starting cell: the corner matching our id
    #[must_use]
    pub fn start(&self) -> Cell {
        self.start
    }

    /// Number of water cells
    #[must_use]
    pub fn water_count(&self) -> usize {
        self.cells.len()
    }

    /// The cell with index `i`, or `None` if `i` is out of range
    #[must_use]
    pub fn cell(&self, i: Ci) -> Option<Cell> {
        self.cells.get(i).copied()
    }

    /// The index of `c`, or `None` if `c` is land or off the map
    #[must_use]
    pub fn index(&self, c: Cell) -> Option<Ci> {
        self.index.get(&c).copied()
    }

    /// The water cell next to `i` in direction `d`, or `None` if that is land,
    /// off the map, or `i` is out of range
    #[must_use]
    pub fn neighbour(&self, i: Ci, d: Direction) -> Option<Ci> {
        let row = self.neighbours.get(i)?;
        let k = DIRECTIONS.iter().position(|&x| x == d)?;
        row.get(k).copied().flatten()
    }

    /// True if `i` is a rock; false for clear water or an out-of-range index
    #[must_use]
    pub fn is_rock(&self, i: Ci) -> bool {
        self.rock.get(i).copied().unwrap_or(false)
    }

    /// The wind blowing during `round`; the same for every ship
    #[must_use]
    pub fn wind(&self, round: Round) -> Direction {
        wind_at(self.wind_seed, round)
    }

    /// False only if `d` points straight into the wind, the one course a ship
    /// cannot sail
    #[must_use]
    pub fn is_open(&self, round: Round, d: Direction) -> bool {
        d.relative_angle(self.wind(round)) != 3
    }

    /// Which courses are open in `round`, in `DIRECTIONS` order; exactly one
    /// is closed
    #[must_use]
    pub fn open_courses(&self, round: Round) -> [bool; 6] {
        let wind = self.wind(round);
        let mut open = [false; 6];
        for (k, &d) in DIRECTIONS.iter().enumerate() {
            open[k] = d.relative_angle(wind) != 3;
        }
        open
    }

    /// Every island on the map, sorted
    #[must_use]
    pub fn islands(&self) -> &[IslandId] {
        &self.islands
    }

    /// Water cells next to `island`, where a ship can moor; empty if unknown
    #[must_use]
    pub fn berths(&self, island: IslandId) -> &[Ci] {
        match self.berths.get(&island) {
            Some(list) => list,
            None => &[],
        }
    }

    /// Islands a ship at `i` can moor at, sorted; empty if none
    #[must_use]
    pub fn islands_beside(&self, i: Ci) -> &[IslandId] {
        match self.islands_beside.get(i) {
            Some(list) => list,
            None => &[],
        }
    }

    /// Cells where the treasure can be: clear water, not touching land and
    /// not on or next to a corner
    #[must_use]
    pub fn admissible(&self) -> &[Ci] {
        &self.admissible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{cell, map};

    fn sea(m: common::geometry::DefaultMap, me: u8) -> SeaMap<common::geometry::DefaultMap> {
        SeaMap::new(m, Params::default(), ShipId(me), Vec::new(), 7)
    }

    #[test]
    fn admissible_avoids_land_rocks_and_corners() {
        let m = map(
            4,
            &[
                (cell(0, 0), Terrain::Island(IslandId(0))),
                (cell(2, 0), Terrain::Cliff),
                (cell(-2, 0), Terrain::Rock),
            ],
        );
        let s = sea(m, 0);
        let ok = |c| s.index(c).is_some_and(|i| s.admissible().contains(&i));

        assert!(!ok(cell(-2, 0)), "rock");
        assert!(!ok(cell(1, 0)), "next to island and cliff");
        assert!(!ok(cell(3, 0)), "next to cliff");
        assert!(!ok(cell(4, 0)), "corner");
        assert!(!ok(cell(3, -3)), "next to corner");
        assert!(ok(cell(0, 2)));
        assert!(ok(cell(-2, 2)));
    }

    #[test]
    fn two_cell_island_has_eight_berths() {
        let id = IslandId(1);
        let m = map(
            3,
            &[(cell(0, 0), Terrain::Island(id)), (cell(1, 0), Terrain::Island(id))],
        );
        let s = sea(m, 0);
        assert_eq!(s.islands(), &[id]);
        assert_eq!(s.berths(id).len(), 8);
        for &i in s.berths(id) {
            assert_eq!(s.islands_beside(i), &[id]);
        }
    }

    #[test]
    fn neighbour_is_symmetric_and_matches_direction() {
        let m = map(3, &[(cell(0, 0), Terrain::Cliff), (cell(1, 1), Terrain::Rock)]);
        let s = sea(m, 0);
        for i in 0..s.water_count() {
            for (k, &d) in DIRECTIONS.iter().enumerate() {
                let Some(j) = s.neighbour(i, d) else { continue };
                assert_eq!(s.neighbour(j, DIRECTIONS[(k + 3) % 6]), Some(i));
                assert_eq!(direction(s.cell(i).unwrap(), s.cell(j).unwrap()), Some(d));
            }
        }
    }

    #[test]
    fn exactly_five_courses_are_open() {
        let s = sea(map(2, &[]), 0);
        for round in 0..200 {
            assert_eq!(s.open_courses(round).iter().filter(|&&o| o).count(), 5);
        }
    }

    #[test]
    fn start_is_own_corner() {
        let m = map(3, &[]);
        let corners = m.corners();
        for id in 0..6u8 {
            assert_eq!(sea(m.clone(), id).start(), corners[usize::from(id)]);
        }
        assert_eq!(sea(m, 9).start(), cell(0, 0));
    }
}
