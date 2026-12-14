//! Archipelago generation.
//!
//! Builds a [`World`] from a game seed and the [`Params`]:
//! 1. refuses params where the ships could see each other at the start,
//! 2. splits the seed into a generation seed and a weather seed,
//! 3. places the islands, then the cliffs, then the rocks,
//! 4. checks that the clear water is connected,
//! 5. chooses the treasure cell,
//! 6. gives each island a true clue and checks that the clues point to the treasure only.
//!
//! If an attempt fails in a way that another seed can fix, it retries with the next seed.
//!
//! Author: `TommasoCattelan`
use rand::rngs::ChaCha12Rng;
use rand::{Rng, SeedableRng};
use std::collections::{BTreeMap, BTreeSet};

// dependencies from the Common Code
use common::clues::Clue;
use common::geometry::{Cell, DefaultMap, Terrain};
use common::shared::{IslandId, Params, Seed};

// delete after the wg merges the conformance branch
use crate::wg::{GenErrItem, GenError};

mod clues;
mod hazards;
mod islands;
mod treasure;
mod water;

use clues::{is_solvable, make_clues};
use hazards::{place_cliffs, place_rocks};
use islands::place_islands;
use treasure::place_treasure;
use water::water_connected;

#[cfg(test)]
mod tests;

/// The world that the generation function produces
#[derive(Debug, Clone)]
pub struct World {
    /// The map of the archipelago
    pub map: DefaultMap,
    /// The treasure cell
    pub treasure: Cell,
    /// The islands of the archipelago sorted by their id
    pub islands: Vec<IslandSpec>,
    /// Seed of the wind
    pub weather_seed: Seed,
}

/// What generation decides about one Island.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IslandSpec {
    /// The identifier of the island
    pub id: IslandId,
    /// The cells of land that the Island occupies
    pub footprint: BTreeSet<Cell>,
    /// The full strength clue
    pub clue: Clue,
    /// The seed for the island's random behaviour, derived from the world seed
    pub seed: Seed,
}

/// How many seeds (the first one and the next ones) `generate` tries before giving up
const MAX_ATTEMPTS: u64 = 100;

/// Generates the archipelago from `seed` and `params`.
///
/// Deterministic: the same seed and params always give the same world.
/// If an attempt fails in a way another seed can fix (water not connected, unsolvable
/// clues, no cell for the treasure), it tries the next seed, up to `MAX_ATTEMPTS` times.
///
/// # Errors
///
/// - `VisionRangeTooHigh` if `archipelago_radius <= vision_range`.
/// - `CantPlace` if an island, cliff or rock cannot be placed (the sea is too crowded).
/// - The last error of the attempts if every attempt failed.
// TODO: make pub(crate) when the Chart::generate calls it
pub fn generate(seed: Seed, params: &Params) -> Result<World, GenError> {
    // the ships must not see each other at the start of the game
    if params.archipelago_radius <= params.vision_range {
        return Err(GenError::VisionRangeTooHigh);
    }

    // splits the seed into two seeds: one for the generation and one for the weather
    let (generation_seed, weather_seed) = generate_seeds(seed);

    // if a world fails we throw it away and try the next seed
    let mut result = Err(GenError::Unsolvable);
    let mut attempt = 0;
    let mut done = false;
    while !done && attempt < MAX_ATTEMPTS {
        result = generate_attempt(generation_seed.wrapping_add(attempt), weather_seed, params);

        // only these errors can be fixed with another seed
        let can_retry = matches!(
            result,
            Err(GenError::WaterNotConnected
                | GenError::Unsolvable
                | GenError::CantPlace {
                    item: GenErrItem::Treasure
                })
        );
        if !can_retry {
            done = true;
        }
        attempt += 1;
    }

    result
}

/// Tries to build the world with one generation seed.
///
/// # Errors
///
/// - `CantPlace` if an island, cliff, rock or the treasure cannot be placed.
/// - `WaterNotConnected` if the clear water is split.
/// - `Unsolvable` if the clues do not leave only the treasure cell.
fn generate_attempt(generation_seed: Seed, weather_seed: Seed, params: &Params) -> Result<World, GenError> {
    // creates a random number generator from the generation seed
    let mut generator = ChaCha12Rng::seed_from_u64(generation_seed);

    // fills the whole archipelago with clear water
    let mut map: BTreeMap<Cell, Terrain> = BTreeMap::new();
    let origin = Cell { q: 0, r: 0 };
    for cell in origin.disc(params.archipelago_radius) {
        map.insert(cell, Terrain::Clear);
    }

    // the forbidden cells: corners and their neighbours
    let forbidden = forbidden_cells(&map, params.archipelago_radius);

    // places the islands on the map
    let islands = place_islands(&mut generator, params, &mut map, &forbidden)?;

    // places the cliffs on the map
    place_cliffs(&mut generator, params, &mut map, &forbidden)?;

    // places the rocks on the map
    place_rocks(&mut generator, params, &mut map, &forbidden)?;

    // checks that the clear water is connected
    if !water_connected(&map) {
        return Err(GenError::WaterNotConnected);
    }

    // places the treasure
    let treasure = place_treasure(&mut generator, &map, &forbidden)?;

    // gives a clue to each island
    let clues = make_clues(&mut generator, &map, &islands, treasure);

    // the clues together must leave only the treasure
    if !is_solvable(&map, treasure, &clues) {
        return Err(GenError::Unsolvable);
    }

    Ok(build_world(
        &mut generator,
        map,
        islands,
        &clues,
        treasure,
        weather_seed,
        params.archipelago_radius,
    ))
}

/// Puts everything together in the final `World` and gives each island its own seed.
///
/// # Panics
///
/// - If `clues` has fewer elements than `islands`.
/// - If `DefaultMap::try_new` refuses the map (it should not: the map is the disc of `radius`).
fn build_world(
    generator: &mut ChaCha12Rng,
    map: BTreeMap<Cell, Terrain>,
    islands: Vec<(IslandId, BTreeSet<Cell>)>,
    clues: &[Clue],
    treasure: Cell,
    weather_seed: Seed,
    radius: u32,
) -> World {
    let mut island_specs = Vec::new();
    for (island_index, (id, footprint)) in islands.into_iter().enumerate() {
        let clue = clues[island_index];
        // seed for the randomness of this single island
        let island_seed = generator.next_u64();
        island_specs.push(IslandSpec {
            id,
            footprint,
            clue,
            seed: island_seed,
        });
    }

    let map = DefaultMap::try_new(radius, map).unwrap();

    World {
        map,
        treasure,
        islands: island_specs,
        weather_seed,
    }
}

/// Splits the game seed into `(generation_seed, weather_seed)`.
///
/// Portable and deterministic: given the same seed it always returns the same pair.
///
/// Uses `ChaCha12Rng`: cryptographically secure (the public weather seed does not reveal the
/// generation seed).
fn generate_seeds(seed: Seed) -> (Seed, Seed) {
    let mut generator = ChaCha12Rng::seed_from_u64(seed);
    let generation_seed = generator.next_u64();
    let weather_seed = generator.next_u64();
    (generation_seed, weather_seed)
}

/// Returns the forbidden cells: the 6 corners of the sea and every neighbour
/// of a corner that is inside the sea.
fn forbidden_cells(map: &BTreeMap<Cell, Terrain>, radius: u32) -> BTreeSet<Cell> {
    let signed_radius = radius.cast_signed();
    let corners = [
        Cell { q: signed_radius, r: 0 },
        Cell {
            q: signed_radius,
            r: -signed_radius,
        },
        Cell {
            q: 0,
            r: -signed_radius,
        },
        Cell {
            q: -signed_radius,
            r: 0,
        },
        Cell {
            q: -signed_radius,
            r: signed_radius,
        },
        Cell { q: 0, r: signed_radius },
    ];

    let mut forbidden = BTreeSet::new();
    for corner in corners {
        forbidden.insert(corner);
        for neighbour in corner.neighbours() {
            if map.contains_key(&neighbour) {
                forbidden.insert(neighbour);
            }
        }
    }

    forbidden
}
