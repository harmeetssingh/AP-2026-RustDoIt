//! Cliff and rock placement.
use rand::RngExt;
use rand::rngs::ChaCha12Rng;
use std::collections::{BTreeMap, BTreeSet};

use common::geometry::{Cell, Terrain};
use common::shared::Params;

// delete after the wg merges the conformance branch
use crate::wg::{GenErrItem, GenError};

use super::islands::is_free;
use super::water::{could_split_water, water_connected};

/// Places `cliff_count` cliffs on random free cells (clear, not forbidden and not next
/// to an island) without splitting the clear water.
///
/// # Errors
///
/// Returns `CantPlace { item: Cliff }` if there is no cell left for a cliff.
pub(super) fn place_cliffs(
    generator: &mut ChaCha12Rng,
    params: &Params,
    map: &mut BTreeMap<Cell, Terrain>,
    forbidden: &BTreeSet<Cell>,
) -> Result<(), GenError> {
    // candidate cells for the cliffs: clear, not forbidden and not next to an island
    let mut candidate_cells = Vec::new();
    for &cell in map.keys() {
        if is_free(map, forbidden, cell) {
            candidate_cells.push(cell);
        }
    }

    // places `cliff_count` cliffs without splitting the water
    for _ in 0..params.cliff_count {
        let mut placed = false;
        while !placed && !candidate_cells.is_empty() {
            let random_index = generator.random_range(0..candidate_cells.len());
            let candidate_cell = candidate_cells.remove(random_index);

            // tries to turn it into a cliff
            map.insert(candidate_cell, Terrain::Cliff);

            // checks if it splits the water
            let mut is_valid = true;
            if could_split_water(map, candidate_cell) {
                is_valid = water_connected(map);
            }

            if is_valid {
                placed = true;
            } else {
                // restores the map as before
                map.insert(candidate_cell, Terrain::Clear);
            }
        }

        // no candidate left for this cliff
        if !placed {
            return Err(GenError::CantPlace {
                item: GenErrItem::Cliff,
            });
        }
    }

    Ok(())
}

/// Places `rock_count` rocks on random clear cells that are not forbidden,
/// without splitting the clear water.
///
/// # Errors
///
/// Returns `CantPlace { item: Rock }` if there is no cell left for a rock.
pub(super) fn place_rocks(
    generator: &mut ChaCha12Rng,
    params: &Params,
    map: &mut BTreeMap<Cell, Terrain>,
    forbidden: &BTreeSet<Cell>,
) -> Result<(), GenError> {
    // candidate cells for the rocks: clear and not forbidden (islands nearby are fine)
    let mut candidate_cells = Vec::new();
    for (&cell, terrain) in map.iter() {
        if *terrain == Terrain::Clear && !forbidden.contains(&cell) {
            candidate_cells.push(cell);
        }
    }

    // places `rock_count` rocks without splitting the clear water
    for _ in 0..params.rock_count {
        let mut placed = false;
        while !placed && !candidate_cells.is_empty() {
            let random_index = generator.random_range(0..candidate_cells.len());
            let candidate_cell = candidate_cells.remove(random_index);

            // tries to turn it into a rock
            map.insert(candidate_cell, Terrain::Rock);

            // checks if it splits the clear water
            let mut is_valid = true;
            if could_split_water(map, candidate_cell) {
                is_valid = water_connected(map);
            }

            if is_valid {
                placed = true;
            } else {
                // restores the map as before
                map.insert(candidate_cell, Terrain::Clear);
            }
        }

        // no candidate left for this rock
        if !placed {
            return Err(GenError::CantPlace { item: GenErrItem::Rock });
        }
    }

    Ok(())
}
