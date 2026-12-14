//! Treasure placement.
use rand::RngExt;
use rand::rngs::ChaCha12Rng;
use std::collections::{BTreeMap, BTreeSet};

use common::geometry::{Cell, Terrain};

// delete after the wg merges the conformance branch
use crate::wg::{GenErrItem, GenError};

use super::islands::is_free;

/// Chooses the treasure cell at random among the free cells that are not next to a cliff.
///
/// # Errors
///
/// Returns `CantPlace { item: Treasure }` if no cell follows these rules.
pub(super) fn place_treasure(
    generator: &mut ChaCha12Rng,
    map: &BTreeMap<Cell, Terrain>,
    forbidden: &BTreeSet<Cell>,
) -> Result<Cell, GenError> {
    let mut candidate_cells = Vec::new();
    for &cell in map.keys() {
        if is_free(map, forbidden, cell) && !next_to_cliff(map, cell) {
            candidate_cells.push(cell);
        }
    }

    // no cell follows the rules: the sea is too crowded
    if candidate_cells.is_empty() {
        return Err(GenError::CantPlace {
            item: GenErrItem::Treasure,
        });
    }

    // picks one of the candidate cells at random
    let random_index = generator.random_range(0..candidate_cells.len());
    Ok(candidate_cells[random_index])
}

/// Returns true if one of the neighbours of the cell is a cliff.
pub(super) fn next_to_cliff(map: &BTreeMap<Cell, Terrain>, cell: Cell) -> bool {
    for neighbour in cell.neighbours() {
        if map.get(&neighbour) == Some(&Terrain::Cliff) {
            return true;
        }
    }

    false
}
