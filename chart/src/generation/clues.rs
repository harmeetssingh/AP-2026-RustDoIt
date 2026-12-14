//! Clue building, clue choice for each island and the solvability check.
use rand::RngExt;
use rand::rngs::ChaCha12Rng;
use std::collections::{BTreeMap, BTreeSet};

use common::clues::{Axis, Bound, Clue};
use common::geometry::{Cell, Terrain};
use common::shared::IslandId;

/// `Within` clue: the smallest disc around `centre` with the treasure inside.
pub(super) fn within_clue(centre: Cell, treasure: Cell) -> Clue {
    let radius = centre.distance(treasure);
    Clue::Within { centre, radius }
}

/// `Beyond` clue: the biggest disc around `centre` with the treasure outside.
///
/// Returns `None` if the treasure is on the centre.
pub(super) fn beyond_clue(centre: Cell, treasure: Cell) -> Option<Clue> {
    let distance = centre.distance(treasure);
    if distance == 0 {
        return None;
    }
    let radius = distance - 1;
    Some(Clue::Beyond { centre, radius })
}

/// `HalfPlane` clues: the 6 clues through the treasure (3 axes, 2 directions each).
pub(super) fn half_plane_clues(treasure: Cell) -> Vec<Clue> {
    let axes = [(Axis::Q, treasure.q), (Axis::R, treasure.r), (Axis::S, treasure.s())];
    let mut clues = Vec::new();
    for (axis, treasure_coordinate) in axes {
        let bound = Bound::AtLeast(treasure_coordinate);
        clues.push(Clue::HalfPlane { axis, bound });
        let bound = Bound::AtMost(treasure_coordinate);
        clues.push(Clue::HalfPlane { axis, bound });
    }
    clues
}

/// `Nearer` clue between two cells: `a` is the one nearer to the treasure.
///
/// Returns `None` if both cells are at the same distance from the treasure.
pub(super) fn nearer_clue(first: Cell, second: Cell, treasure: Cell) -> Option<Clue> {
    let first_distance = first.distance(treasure);
    let second_distance = second.distance(treasure);
    if first_distance == second_distance {
        return None;
    }
    if first_distance < second_distance {
        Some(Clue::Nearer { a: first, b: second })
    } else {
        Some(Clue::Nearer { a: second, b: first })
    }
}

/// Gives one true clue to each island, in the same order as `islands`.
///
/// Each clue tries to cut the possible cells in half; the last one tries to leave only the treasure.
pub(super) fn make_clues(
    generator: &mut ChaCha12Rng,
    map: &BTreeMap<Cell, Terrain>,
    islands: &[(IslandId, BTreeSet<Cell>)],
    treasure: Cell,
) -> Vec<Clue> {
    // cells where the treasure could be: at the start, all the water
    let mut possible_cells = Vec::new();
    for (&cell, terrain) in map {
        if terrain.is_water() {
            possible_cells.push(cell);
        }
    }

    // a random kind of clue for each island
    let mut clue_kinds = Vec::new();
    for _ in 0..islands.len() {
        clue_kinds.push(generator.random_range(0..4));
    }

    let mut clues = Vec::new();
    for (island_index, (id, footprint)) in islands.iter().enumerate() {
        let candidates = candidate_clues(islands, *id, footprint, treasure, clue_kinds[island_index]);
        // each clue should cut about half, the last one must leave only the treasure
        let mut target_cells = possible_cells.len() / 2;
        if island_index + 1 == islands.len() {
            target_cells = 1;
        }
        let chosen_clue = best_clue(&candidates, &possible_cells, &clues, target_cells);

        // keeps the cells where the clue holds
        let mut still_possible = Vec::new();
        for cell in possible_cells {
            if chosen_clue.holds(cell) {
                still_possible.push(cell);
            }
        }
        possible_cells = still_possible;
        clues.push(chosen_clue);
    }

    clues
}

/// Returns the true clues of one kind that island `id` can give.
///
/// Kinds: 0 = `Within`, 1 = `Beyond`, 2 = `HalfPlane`, 3 = `Nearer`.
/// Falls back to the `HalfPlane` clues if there is no clue of the chosen kind,
/// so the result is never empty.
pub(super) fn candidate_clues(
    islands: &[(IslandId, BTreeSet<Cell>)],
    id: IslandId,
    footprint: &BTreeSet<Cell>,
    treasure: Cell,
    kind: usize,
) -> Vec<Clue> {
    // half planes don't need the island cells
    if kind == 2 {
        return half_plane_clues(treasure);
    }

    let mut candidates = Vec::new();

    for &cell in footprint {
        match kind {
            // disc around an island cell
            0 => candidates.push(within_clue(cell, treasure)),
            // outside a disc around an island cell
            1 => {
                if let Some(clue) = beyond_clue(cell, treasure) {
                    candidates.push(clue);
                }
            }
            // nearer to this island than to another one
            3 => {
                for (other_id, other_footprint) in islands {
                    if *other_id != id {
                        for &other_cell in other_footprint {
                            if let Some(clue) = nearer_clue(cell, other_cell, treasure) {
                                candidates.push(clue);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // no true clue of this kind (can happen with Nearer): use a half plane
    if candidates.is_empty() {
        candidates = half_plane_clues(treasure);
    }

    candidates
}

/// Returns the candidate that leaves the number of possible cells closest to `target`,
/// skipping clues already given.
///
/// If every candidate was already given, returns the first candidate.
///
/// # Panics
///
/// Panics if `candidates` is empty.
pub(super) fn best_clue(candidates: &[Clue], possible: &[Cell], given: &[Clue], target: usize) -> Clue {
    let mut best_candidate = candidates[0];
    let mut best_distance = usize::MAX;

    for &clue in candidates {
        // cells left with this clue
        let mut cells_left: usize = 0;
        for &cell in possible {
            if clue.holds(cell) {
                cells_left += 1;
            }
        }

        // how far this clue is from the target
        let distance_from_target = cells_left.abs_diff(target);
        if distance_from_target < best_distance && !given.contains(&clue) {
            best_candidate = clue;
            best_distance = distance_from_target;
        }
    }

    best_candidate
}
/// Returns true if the clues together leave exactly one water cell, and it is the treasure.
pub(super) fn is_solvable(map: &BTreeMap<Cell, Terrain>, treasure: Cell, clues: &[Clue]) -> bool {
    let mut remaining_cells = Vec::new();
    for (&cell, terrain) in map {
        if terrain.is_water() {
            // does every clue hold on this cell?
            let mut all_hold = true;
            for clue in clues {
                if !clue.holds(cell) {
                    all_hold = false;
                }
            }
            if all_hold {
                remaining_cells.push(cell);
            }
        }
    }

    // only one cell is left, and it is the treasure
    remaining_cells.len() == 1 && remaining_cells[0] == treasure
}
