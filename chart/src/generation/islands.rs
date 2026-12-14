//! Island placement and growth, and the free cell checks they use.
use rand::RngExt;
use rand::rngs::ChaCha12Rng;
use rand::seq::SliceRandom;
use std::collections::{BTreeMap, BTreeSet};

use common::geometry::{Cell, Terrain};
use common::shared::{IslandId, Params};

// delete after the wg merges the conformance branch
use crate::wg::{GenErrItem, GenError};

use super::water::{could_split_water, water_connected};

/// Places `island_count` islands on the map and returns their ids and footprints.
///
/// How it works:
/// 1. Places single cell islands on random free cells.
/// 2. Grows the islands in turns, one cell at a time, until they reach a random target size
///    or cannot grow anymore without making the world invalid.
///
/// # Errors
///
/// Returns `CantPlace { item: Island }` if there is no free cell left for an island.
pub(super) fn place_islands(
    generator: &mut ChaCha12Rng,
    params: &Params,
    map: &mut BTreeMap<Cell, Terrain>,
    forbidden: &BTreeSet<Cell>,
) -> Result<Vec<(IslandId, BTreeSet<Cell>)>, GenError> {
    let mut islands = Vec::new();

    // every cell where an island could start
    let mut free_cells = Vec::new();
    for &cell in map.keys() {
        if is_free(map, forbidden, cell) {
            free_cells.push(cell);
        }
    }

    // puts each island on a random free cell of the map
    for id in 0..params.island_count {
        if free_cells.is_empty() {
            return Err(GenError::CantPlace {
                item: GenErrItem::Island,
            });
        }

        let random_index = generator.random_range(0..free_cells.len());
        let start_cell = free_cells[random_index];
        map.insert(start_cell, Terrain::Island(IslandId(id)));

        // the footprint of the island (starts with size 1)
        let mut footprint = BTreeSet::new();
        footprint.insert(start_cell);
        islands.push((IslandId(id), footprint));

        // keeps only the cells that are still free now that the island is placed
        let mut still_free = Vec::new();
        for cell in free_cells {
            if is_free(map, forbidden, cell) {
                still_free.push(cell);
            }
        }
        free_cells = still_free;
    }

    // grows the islands
    grow_islands(generator, params, map, forbidden, &mut islands);

    Ok(islands)
}

/// Grows every island in turns, one cell per turn, until it reaches a random
/// target size or has no cell left to grow into.
///
/// A cell is kept only if the clear water stays connected and there is still room
/// for `cliff_count + rock_count` cells. An island that cannot grow is skipped.
pub(super) fn grow_islands(
    generator: &mut ChaCha12Rng,
    params: &Params,
    map: &mut BTreeMap<Cell, Terrain>,
    forbidden: &BTreeSet<Cell>,
    islands: &mut [(IslandId, BTreeSet<Cell>)],
) {
    if islands.is_empty() {
        return;
    }

    // number of clear cells that are not forbidden
    let mut usable_cells = 0;
    for (cell, terrain) in map.iter() {
        if *terrain == Terrain::Clear && !forbidden.contains(cell) {
            usable_cells += 1;
        }
    }
    // number of islands (each one has size 1 now)
    let island_count = islands.len();
    // random number of extra cells, shared by all the islands, to grow into
    let mut extra_cells_budget = generator.random_range(0..=usable_cells);

    // splits the budget: each island gets a random part (it can be 0), the last one gets the rest
    let mut target_sizes = Vec::new();
    for island_index in 0..island_count {
        let extra_cells = if island_index == island_count - 1 {
            extra_cells_budget // the last island takes what is left of the budget
        } else {
            generator.random_range(0..=extra_cells_budget)
        };
        // counts the start cell too
        target_sizes.push(1 + extra_cells);
        extra_cells_budget -= extra_cells;
    }
    // so island 0 is not always the biggest
    target_sizes.shuffle(generator);

    // cells to keep for the cliffs and rocks
    let reserved_cells = usize::from(params.cliff_count) + usize::from(params.rock_count);
    // cells where a cliff could go (a cell that is good for a cliff is also good for a rock)
    let mut cliff_room = room_for_cliffs(map, forbidden);

    // grows the islands until no island grew in a whole turn
    let mut any_island_grew = true;
    while any_island_grew {
        any_island_grew = false;

        for island_index in 0..islands.len() {
            let id = islands[island_index].0;

            // every cell this island could grow into, in sorted order
            // (stays empty if the island already reached its target)
            let mut candidates = Vec::new();
            if islands[island_index].1.len() < target_sizes[island_index] {
                for &cell in &islands[island_index].1 {
                    for neighbour in cell.neighbours() {
                        if can_grow_into(map, forbidden, neighbour, id) && !candidates.contains(&neighbour) {
                            candidates.push(neighbour);
                        }
                    }
                }
                candidates.sort();
            }

            // tries random candidates until one is placed or none are left
            let mut placed = false;
            while !placed && !candidates.is_empty() {
                let random_index = generator.random_range(0..candidates.len());
                let candidate_cell = candidates.remove(random_index);

                let free_before = free_around(map, forbidden, candidate_cell);
                map.insert(candidate_cell, Terrain::Island(id));
                let room_after = cliff_room - (free_before - free_around(map, forbidden, candidate_cell));

                // enough room left for cliffs and rocks?
                let mut is_valid = room_after >= reserved_cells;
                if is_valid && could_split_water(map, candidate_cell) {
                    // checks the whole map only when the cell could split the water
                    is_valid = water_connected(map);
                }

                if is_valid {
                    // the cell is good: keep it
                    cliff_room = room_after;
                    islands[island_index].1.insert(candidate_cell);
                    any_island_grew = true;
                    placed = true;
                } else {
                    // undo: this cell would split the water or leave no room for cliffs and rocks
                    map.insert(candidate_cell, Terrain::Clear);
                }
            }
        }
    }
}

/// Returns true if the cell is free: clear, not forbidden and not next to any island.
///
/// A free cell can host a new island, a cliff or the treasure.
pub(super) fn is_free(map: &BTreeMap<Cell, Terrain>, forbidden: &BTreeSet<Cell>, cell: Cell) -> bool {
    if map.get(&cell) != Some(&Terrain::Clear) || forbidden.contains(&cell) {
        return false;
    }

    for neighbour in cell.neighbours() {
        if matches!(map.get(&neighbour), Some(Terrain::Island(_))) {
            return false;
        }
    }

    true
}

/// Returns true if island `id` can grow into the cell: the cell is clear,
/// not forbidden and not next to a different island.
pub(super) fn can_grow_into(
    map: &BTreeMap<Cell, Terrain>,
    forbidden: &BTreeSet<Cell>,
    cell: Cell,
    id: IslandId,
) -> bool {
    if map.get(&cell) != Some(&Terrain::Clear) || forbidden.contains(&cell) {
        return false;
    }

    // checks that the cell is not a neighbour of another island
    for neighbour in cell.neighbours() {
        let terrain = map.get(&neighbour);
        if matches!(terrain, Some(Terrain::Island(_))) && terrain != Some(&Terrain::Island(id)) {
            return false;
        }
    }

    true
}

/// Counts the cells where a cliff could go: clear, not forbidden and not next to an island.
pub(super) fn room_for_cliffs(map: &BTreeMap<Cell, Terrain>, forbidden: &BTreeSet<Cell>) -> usize {
    let mut free_cells = 0;
    for &cell in map.keys() {
        if is_free(map, forbidden, cell) {
            free_cells += 1;
        }
    }
    free_cells
}

/// Counts the free cells among `cell` and its 6 neighbours.
pub(super) fn free_around(map: &BTreeMap<Cell, Terrain>, forbidden: &BTreeSet<Cell>, cell: Cell) -> usize {
    let mut free_cells = 0;
    if is_free(map, forbidden, cell) {
        free_cells += 1;
    }
    for neighbour in cell.neighbours() {
        if is_free(map, forbidden, neighbour) {
            free_cells += 1;
        }
    }
    free_cells
}
