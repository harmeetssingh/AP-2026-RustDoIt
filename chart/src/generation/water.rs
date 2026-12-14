//! Clear water connection checks.
use std::collections::{BTreeMap, BTreeSet};

use common::geometry::{Cell, Terrain};

/// Returns true if every clear water cell can reach every other clear water cell
/// moving only through clear water (rocks block the way).
///
/// A map with no clear water counts as connected.
pub(super) fn water_connected(map: &BTreeMap<Cell, Terrain>) -> bool {
    let mut clear_cells = Vec::new();
    for (&cell, terrain) in map {
        // only clear water counts, rocks are not a way through
        if *terrain == Terrain::Clear {
            clear_cells.push(cell);
        }
    }

    if clear_cells.is_empty() {
        return true;
    }

    let mut visited = BTreeSet::new();
    // the visit starts from the first clear cell
    let mut to_visit = vec![clear_cells[0]];
    visited.insert(clear_cells[0]);

    // takes one cell at a time until the list is empty
    while let Some(cell) = to_visit.pop() {
        for neighbour in cell.neighbours() {
            let is_clear = map.get(&neighbour) == Some(&Terrain::Clear);

            // a clear cell we have not seen yet: remember it and visit it later
            if is_clear && !visited.contains(&neighbour) {
                visited.insert(neighbour);
                to_visit.push(neighbour);
            }
        }
    }

    // if we reached all the clear water then the water is connected
    visited.len() == clear_cells.len()
}

/// Returns true if turning `cell` into land could split the clear water.
///
/// `neighbours()` goes around the cell in order, so we count the separate
/// groups of clear water next to it. With 0 or 1 group the water around the cell
/// stays connected; with 2 or more groups the water might split.
///
/// A rock counts as water, but it does not connect the water
/// because a ship can't sail through it without getting damaged.
pub(super) fn could_split_water(map: &BTreeMap<Cell, Terrain>, cell: Cell) -> bool {
    let neighbours = cell.neighbours();
    let mut water_groups = 0;
    for index in 0..6 {
        // if this neighbour is clear
        if let Some(Terrain::Clear) = map.get(&neighbours[index]) {
            let next_terrain = map.get(&neighbours[(index + 1) % 6]);
            // if the next neighbour is not clear then a group of water ends here
            if next_terrain != Some(&Terrain::Clear) {
                water_groups += 1;
            }
        }
    }
    water_groups >= 2
}
