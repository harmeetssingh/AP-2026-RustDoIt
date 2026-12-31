//! Unit tests for `generation`.
//!
//! Checks each step of the generation on its own (seeds, forbidden cells, islands, cliffs,
//! rocks, water connection, treasure, clues, solvability) and the whole `generate` function:
//! the rules each step must follow, the cases where it must fail, and that it is deterministic.
//!
//! Author: `TommasoCattelan`

use super::*;

use super::clues::{beyond_clue, half_plane_clues, is_solvable, make_clues, nearer_clue, within_clue};
use super::hazards::{place_cliffs, place_rocks};
use super::islands::{can_grow_into, is_free, place_islands, room_for_cliffs};
use super::treasure::{next_to_cliff, place_treasure};
use super::water::{could_split_water, water_connected};

/// Helper: returns a sea of clear water with the given radius.
fn empty_sea(radius: u32) -> BTreeMap<Cell, Terrain> {
    let mut sea = BTreeMap::new();
    let origin = Cell { q: 0, r: 0 };
    for cell in origin.disc(radius) {
        sea.insert(cell, Terrain::Clear);
    }

    sea
}

/// Helper: places the islands on the given sea (the sea is changed in place).
///
/// # Errors
///
/// Returns the error of `place_islands`.
fn place_on_empty_sea(
    seed: Seed,
    params: &Params,
    sea: &mut BTreeMap<Cell, Terrain>,
) -> Result<Vec<(IslandId, BTreeSet<Cell>)>, GenError> {
    let forbidden = forbidden_cells(sea, params.archipelago_radius);
    let mut generator = ChaCha12Rng::seed_from_u64(seed);
    place_islands(&mut generator, params, sea, &forbidden)
}

/// Helper: places the islands and then the cliffs on the given sea.
///
/// # Errors
///
/// Returns the first error of `place_islands` or `place_cliffs`.
fn place_islands_and_cliffs(seed: Seed, params: &Params, sea: &mut BTreeMap<Cell, Terrain>) -> Result<(), GenError> {
    let forbidden = forbidden_cells(sea, params.archipelago_radius);
    let mut generator = ChaCha12Rng::seed_from_u64(seed);
    place_islands(&mut generator, params, sea, &forbidden)?;
    place_cliffs(&mut generator, params, sea, &forbidden)
}

/// Helper: places the islands, the cliffs and then the rocks on the given sea.
///
/// # Errors
///
/// Returns the first error of `place_islands`, `place_cliffs` or `place_rocks`.
fn place_islands_cliffs_and_rocks(
    seed: Seed,
    params: &Params,
    sea: &mut BTreeMap<Cell, Terrain>,
) -> Result<(), GenError> {
    let forbidden = forbidden_cells(sea, params.archipelago_radius);
    let mut generator = ChaCha12Rng::seed_from_u64(seed);
    place_islands(&mut generator, params, sea, &forbidden)?;
    place_cliffs(&mut generator, params, sea, &forbidden)?;
    place_rocks(&mut generator, params, sea, &forbidden)
}

/// Helper: places the islands, cliffs and rocks, then returns the treasure cell.
///
/// # Errors
///
/// Returns the first error of the placing steps.
fn place_everything_and_treasure(
    seed: Seed,
    params: &Params,
    sea: &mut BTreeMap<Cell, Terrain>,
) -> Result<Cell, GenError> {
    let forbidden = forbidden_cells(sea, params.archipelago_radius);
    let mut generator = ChaCha12Rng::seed_from_u64(seed);
    place_islands(&mut generator, params, sea, &forbidden)?;
    place_cliffs(&mut generator, params, sea, &forbidden)?;
    place_rocks(&mut generator, params, sea, &forbidden)?;
    place_treasure(&mut generator, sea, &forbidden)
}

/// Tests for splitting the game seed.
mod seeds {
    use super::*;

    /// The same game seed always gives the same pair of seeds.
    #[test]
    fn generate_seeds_is_deterministic() {
        assert_eq!(generate_seeds(42), generate_seeds(42));
    }
}

/// Tests for the vision range check.
mod vision {
    use super::*;

    /// A radius smaller than the vision range is refused.
    #[test]
    fn radius_smaller_than_vision_range_is_refused() {
        let params = Params::default().with_archipelago_radius(1).with_vision_range(2);
        assert_eq!(generate(42, &params).unwrap_err(), GenError::VisionRangeTooHigh);
    }

    /// A radius equal to the vision range is refused too.
    #[test]
    fn radius_equal_to_vision_range_is_refused() {
        let params = Params::default().with_archipelago_radius(1).with_vision_range(1);
        assert_eq!(generate(42, &params).unwrap_err(), GenError::VisionRangeTooHigh);
    }
}

/// Tests for the forbidden cells, the free cells, the water checks and the island placement.
mod islands {
    use super::*;

    // forbidden cells checks:

    /// With radius 2 the 6 corners and their neighbours make 18 forbidden cells.
    #[test]
    fn radius_2_has_18_forbidden_cells() {
        let sea = empty_sea(2);
        assert_eq!(forbidden_cells(&sea, 2).len(), 18);
    }

    /// With radius 3 the 6 corners and their neighbours make 24 forbidden cells.
    #[test]
    fn radius_3_has_24_forbidden_cells() {
        let sea = empty_sea(3);
        assert_eq!(forbidden_cells(&sea, 3).len(), 24);
    }

    /// With radius 2 every cell is forbidden except the origin.
    #[test]
    fn radius_2_leaves_only_the_origin_free() {
        let sea = empty_sea(2);
        let forbidden = forbidden_cells(&sea, 2);
        for &cell in sea.keys() {
            if cell == (Cell { q: 0, r: 0 }) {
                assert!(!forbidden.contains(&cell));
            } else {
                assert!(forbidden.contains(&cell));
            }
        }
    }

    /// A corner is forbidden, so it is not free.
    #[test]
    fn forbidden_cell_is_not_free() {
        let sea = empty_sea(3);
        let forbidden = forbidden_cells(&sea, 3);
        let corner = Cell { q: 3, r: 0 };
        assert!(!is_free(&sea, &forbidden, corner));
    }

    /// A cell next to an island is not free, a cell two steps away is.
    #[test]
    fn cell_next_to_an_island_is_not_free() {
        let mut sea = empty_sea(3);
        let forbidden = BTreeSet::new();
        sea.insert(Cell { q: 0, r: 0 }, Terrain::Island(IslandId(0)));
        assert!(!is_free(&sea, &forbidden, Cell { q: 1, r: 0 }));
        assert!(is_free(&sea, &forbidden, Cell { q: 2, r: 0 }));
    }

    /// An island can grow next to itself, but another island cannot grow next to it.
    #[test]
    fn island_can_grow_next_to_itself_but_not_next_to_another() {
        let mut sea = empty_sea(3);
        let forbidden = BTreeSet::new();
        sea.insert(Cell { q: 0, r: 0 }, Terrain::Island(IslandId(0)));
        let next_to_it = Cell { q: 1, r: 0 };
        assert!(can_grow_into(&sea, &forbidden, next_to_it, IslandId(0)));
        assert!(!can_grow_into(&sea, &forbidden, next_to_it, IslandId(1)));
    }

    /// A sea with only clear water is connected.
    #[test]
    fn empty_sea_water_is_connected() {
        assert!(water_connected(&empty_sea(3)));
    }

    /// A line of cliffs across the map splits the water.
    #[test]
    fn a_wall_of_land_splits_the_water() {
        let mut sea = empty_sea(3);
        // a line of land across the whole map, from one edge to the other
        for r in -3..=3 {
            sea.insert(Cell { q: 0, r }, Terrain::Cliff);
        }
        assert!(!water_connected(&sea));
    }

    /// A cell surrounded by clear water cannot split the water.
    #[test]
    fn cell_in_open_water_cannot_split_the_water() {
        let sea = empty_sea(3);
        assert!(!could_split_water(&sea, Cell { q: 0, r: 0 }));
    }

    /// A cell between two opposite cliffs could split the water.
    #[test]
    fn cell_between_two_lands_could_split_the_water() {
        let mut sea = empty_sea(3);
        let cell = Cell { q: 0, r: 0 };
        // land on two opposite sides: East and West
        sea.insert(Cell { q: 1, r: 0 }, Terrain::Cliff);
        sea.insert(Cell { q: -1, r: 0 }, Terrain::Cliff);
        assert!(could_split_water(&sea, cell));
    }

    /// A line of rocks across the map splits the clear water too.
    #[test]
    fn a_wall_of_rocks_splits_the_water() {
        let mut sea = empty_sea(3);
        // rocks are water, but ships cannot sail through them
        for r in -3..=3 {
            sea.insert(Cell { q: 0, r }, Terrain::Rock);
        }
        assert!(!water_connected(&sea));
    }

    /// A cell between two opposite rocks could split the clear water.
    #[test]
    fn cell_between_two_rocks_could_split_the_water() {
        let mut sea = empty_sea(3);
        let cell = Cell { q: 0, r: 0 };
        // rocks on two opposite sides: East and West
        sea.insert(Cell { q: 1, r: 0 }, Terrain::Rock);
        sea.insert(Cell { q: -1, r: 0 }, Terrain::Rock);
        assert!(could_split_water(&sea, cell));
    }

    /// With radius 1 every cell is forbidden, so not even one island fits.
    #[test]
    fn radius_1_cant_place_one_island() {
        let params = Params::default().with_archipelago_radius(1).with_island_count(1);
        let mut sea = empty_sea(1);
        let result = place_on_empty_sea(0, &params, &mut sea);
        assert_eq!(
            result,
            Err(GenError::CantPlace {
                item: GenErrItem::Island
            })
        );
    }

    /// With radius 2 the only island goes on the origin, the only free cell.
    #[test]
    fn radius_2_one_island_goes_on_the_origin() {
        let params = Params::default().with_archipelago_radius(2).with_island_count(1);
        let mut sea = empty_sea(2);
        let islands = place_on_empty_sea(0, &params, &mut sea).unwrap();
        let origin = Cell { q: 0, r: 0 };

        assert_eq!(islands.len(), 1);
        assert!(islands[0].1.contains(&origin));
        assert_eq!(sea.get(&origin), Some(&Terrain::Island(IslandId(0))));
    }

    /// With radius 2 there is only one free cell, so a second island does not fit.
    #[test]
    fn radius_2_cant_place_two_islands() {
        let params = Params::default().with_archipelago_radius(2).with_island_count(2);
        let mut sea = empty_sea(2);
        let result = place_on_empty_sea(0, &params, &mut sea);
        assert_eq!(
            result,
            Err(GenError::CantPlace {
                item: GenErrItem::Island
            })
        );
    }

    /// Asking for zero islands gives an empty list and no error.
    #[test]
    fn zero_islands_is_fine() {
        let params = Params::default().with_island_count(0);
        let mut sea = empty_sea(params.archipelago_radius);
        let result = place_on_empty_sea(0, &params, &mut sea);
        assert_eq!(result, Ok(Vec::new()));
    }

    /// With default params over a few seeds: the right number of islands with ids in order,
    /// each cell on the map as its island, never forbidden and never touching another island.
    #[test]
    fn islands_follow_the_rules() {
        let params = Params::default();
        for seed in 0..10 {
            let mut sea = empty_sea(params.archipelago_radius);
            let forbidden = forbidden_cells(&sea, params.archipelago_radius);
            let islands = place_on_empty_sea(seed, &params, &mut sea).unwrap();

            assert_eq!(islands.len(), usize::from(params.island_count));
            for (island_index, (id, _)) in islands.iter().enumerate() {
                assert_eq!(usize::from(id.0), island_index);
            }

            for (id, footprint) in &islands {
                for cell in footprint {
                    // on the map as this island, and never forbidden
                    assert_eq!(sea.get(cell), Some(&Terrain::Island(*id)));
                    assert!(!forbidden.contains(cell));

                    // never touching another island
                    for neighbour in cell.neighbours() {
                        if let Some(Terrain::Island(other_id)) = sea.get(&neighbour) {
                            assert_eq!(other_id, id);
                        }
                    }
                }
            }
        }
    }

    /// Every island is a single connected piece of land (checked with a visit from its first cell).
    #[test]
    fn every_footprint_is_connected() {
        let params = Params::default();
        for seed in 0..10 {
            let mut sea = empty_sea(params.archipelago_radius);
            let islands = place_on_empty_sea(seed, &params, &mut sea).unwrap();
            for (_, footprint) in islands {
                let first_cell = *footprint.iter().next().unwrap();
                let mut visited = BTreeSet::new();
                visited.insert(first_cell);
                let mut to_visit = vec![first_cell];
                while let Some(cell) = to_visit.pop() {
                    for neighbour in cell.neighbours() {
                        if footprint.contains(&neighbour) && !visited.contains(&neighbour) {
                            visited.insert(neighbour);
                            to_visit.push(neighbour);
                        }
                    }
                }
                assert_eq!(visited.len(), footprint.len());
            }
        }
    }

    /// After placing the islands the water is still connected and there is room for the cliffs and rocks.
    #[test]
    fn water_stays_connected_and_room_is_left() {
        let params = Params::default();
        let reserved_cells = usize::from(params.cliff_count) + usize::from(params.rock_count);
        for seed in 0..10 {
            let mut sea = empty_sea(params.archipelago_radius);
            let forbidden = forbidden_cells(&sea, params.archipelago_radius);
            place_on_empty_sea(seed, &params, &mut sea).unwrap();
            assert!(water_connected(&sea));
            assert!(room_for_cliffs(&sea, &forbidden) >= reserved_cells);
        }
    }

    /// The same seed places the same islands on the same map.
    #[test]
    fn place_islands_is_deterministic() {
        let params = Params::default();
        let mut sea_a = empty_sea(params.archipelago_radius);
        let mut sea_b = empty_sea(params.archipelago_radius);
        let result_a = place_on_empty_sea(7, &params, &mut sea_a);
        let result_b = place_on_empty_sea(7, &params, &mut sea_b);
        assert_eq!(result_a, result_b);
        assert_eq!(sea_a, sea_b);
    }
}

/// Tests for the cliff placement.
mod cliffs {
    use super::*;

    /// With radius 1 every cell is forbidden, so not even one cliff fits.
    #[test]
    fn radius_1_cant_place_one_cliff() {
        let params = Params::default()
            .with_archipelago_radius(1)
            .with_island_count(0)
            .with_cliff_count(1);
        let mut sea = empty_sea(1);
        let result = place_islands_and_cliffs(0, &params, &mut sea);
        assert_eq!(
            result,
            Err(GenError::CantPlace {
                item: GenErrItem::Cliff
            })
        );
    }

    /// With radius 2 and no islands the only cliff goes on the origin.
    #[test]
    fn radius_2_one_cliff_goes_on_the_origin() {
        let params = Params::default()
            .with_archipelago_radius(2)
            .with_island_count(0)
            .with_cliff_count(1);
        let mut sea = empty_sea(2);
        let result = place_islands_and_cliffs(0, &params, &mut sea);
        assert_eq!(result, Ok(()));
        assert_eq!(sea.get(&Cell { q: 0, r: 0 }), Some(&Terrain::Cliff));
    }

    /// With radius 2 there is only one free cell, so a second cliff does not fit.
    #[test]
    fn radius_2_cant_place_two_cliffs() {
        let params = Params::default()
            .with_archipelago_radius(2)
            .with_island_count(0)
            .with_cliff_count(2);
        let mut sea = empty_sea(2);
        let result = place_islands_and_cliffs(0, &params, &mut sea);
        assert_eq!(
            result,
            Err(GenError::CantPlace {
                item: GenErrItem::Cliff
            })
        );
    }

    /// With radius 2 the island takes the only free cell, so the cliff does not fit.
    #[test]
    fn radius_2_cant_place_a_cliff_after_an_island() {
        let params = Params::default()
            .with_archipelago_radius(2)
            .with_island_count(1)
            .with_cliff_count(1);
        let mut sea = empty_sea(2);
        let result = place_islands_and_cliffs(0, &params, &mut sea);
        assert_eq!(
            result,
            Err(GenError::CantPlace {
                item: GenErrItem::Cliff
            })
        );
    }

    /// Asking for zero cliffs gives no error.
    #[test]
    fn zero_cliffs_is_fine() {
        let params = Params::default().with_island_count(0).with_cliff_count(0);
        let mut sea = empty_sea(params.archipelago_radius);
        let result = place_islands_and_cliffs(0, &params, &mut sea);
        assert_eq!(result, Ok(()));
    }

    /// With default params over a few seeds: the right number of cliffs, never forbidden,
    /// never next to an island, and the water stays connected.
    #[test]
    fn cliffs_follow_the_rules() {
        let params = Params::default();
        // generates some test worlds
        for seed in 0..10 {
            let mut sea = empty_sea(params.archipelago_radius);
            let forbidden = forbidden_cells(&sea, params.archipelago_radius);
            place_islands_and_cliffs(seed, &params, &mut sea).unwrap();

            let mut cliff_count = 0;
            for (cell, terrain) in &sea {
                if *terrain == Terrain::Cliff {
                    cliff_count += 1;

                    // checks that a cliff is not on a forbidden cell
                    assert!(!forbidden.contains(cell));

                    // checks that a cliff is not next to an island
                    for neighbour in cell.neighbours() {
                        assert!(!matches!(sea.get(&neighbour), Some(Terrain::Island(_))));
                    }
                }
            }

            // checks the number of cliffs
            assert_eq!(cliff_count, usize::from(params.cliff_count));
            // checks that the water is connected
            assert!(water_connected(&sea));
        }
    }

    /// The same seed places the same cliffs on the same map.
    #[test]
    fn place_cliffs_is_deterministic() {
        let params = Params::default();
        let mut sea_a = empty_sea(params.archipelago_radius);
        let mut sea_b = empty_sea(params.archipelago_radius);
        let result_a = place_islands_and_cliffs(7, &params, &mut sea_a);
        let result_b = place_islands_and_cliffs(7, &params, &mut sea_b);
        assert_eq!(result_a, result_b);
        assert_eq!(sea_a, sea_b);
    }
}

/// Tests for the rock placement.
mod rocks {
    use super::*;

    /// With radius 2 and nothing else on the map the only rock goes on the origin.
    #[test]
    fn radius_2_one_rock_goes_on_the_origin() {
        let params = Params::default()
            .with_archipelago_radius(2)
            .with_island_count(0)
            .with_cliff_count(0)
            .with_rock_count(1);
        let mut sea = empty_sea(2);
        let result = place_islands_cliffs_and_rocks(0, &params, &mut sea);
        assert_eq!(result, Ok(()));
        assert_eq!(sea.get(&Cell { q: 0, r: 0 }), Some(&Terrain::Rock));
    }

    /// With radius 2 the cliff takes the only allowed cell, so the rock does not fit.
    #[test]
    fn radius_2_cant_place_a_rock_after_a_cliff() {
        let params = Params::default()
            .with_archipelago_radius(2)
            .with_island_count(0)
            .with_cliff_count(1)
            .with_rock_count(1);
        let mut sea = empty_sea(2);
        let result = place_islands_cliffs_and_rocks(0, &params, &mut sea);
        assert_eq!(result, Err(GenError::CantPlace { item: GenErrItem::Rock }));
    }

    /// Asking for zero rocks gives no error.
    #[test]
    fn zero_rocks_is_fine() {
        let params = Params::default()
            .with_island_count(0)
            .with_cliff_count(0)
            .with_rock_count(0);
        let mut sea = empty_sea(params.archipelago_radius);
        let result = place_islands_cliffs_and_rocks(0, &params, &mut sea);
        assert_eq!(result, Ok(()));
    }

    /// With default params over a few seeds: the right number of rocks, never forbidden,
    /// and the clear water stays connected.
    #[test]
    fn rocks_follow_the_rules() {
        let params = Params::default();
        // generates some test worlds
        for seed in 0..10 {
            let mut sea = empty_sea(params.archipelago_radius);
            let forbidden = forbidden_cells(&sea, params.archipelago_radius);
            place_islands_cliffs_and_rocks(seed, &params, &mut sea).unwrap();

            let mut rock_count = 0;
            for (cell, terrain) in &sea {
                if *terrain == Terrain::Rock {
                    rock_count += 1;
                    // checks that a rock is not on a forbidden cell
                    assert!(!forbidden.contains(cell));
                }
            }

            // checks the number of rocks
            assert_eq!(rock_count, usize::from(params.rock_count));
            // checks that the clear water is still connected
            assert!(water_connected(&sea));
        }
    }

    /// The same seed places the same rocks on the same map.
    #[test]
    fn place_rocks_is_deterministic() {
        let params = Params::default();
        let mut sea_a = empty_sea(params.archipelago_radius);
        let mut sea_b = empty_sea(params.archipelago_radius);
        let result_a = place_islands_cliffs_and_rocks(7, &params, &mut sea_a);
        let result_b = place_islands_cliffs_and_rocks(7, &params, &mut sea_b);
        assert_eq!(result_a, result_b);
        assert_eq!(sea_a, sea_b);
    }
}

/// Tests for the water connection of the whole generation.
mod water {
    use super::*;

    /// With default params `generate` never fails because the clear water is split.
    #[test]
    fn generate_never_splits_the_clear_water() {
        let params = Params::default();
        for seed in 0..10 {
            let result = generate(seed, &params);
            assert!(!matches!(result, Err(GenError::WaterNotConnected)));
        }
    }
}

/// Tests for the treasure placement.
mod treasure {
    use super::*;

    /// With radius 2 and an empty map the treasure goes on the origin, the only free cell.
    #[test]
    fn radius_2_treasure_goes_on_the_origin() {
        let params = Params::default()
            .with_archipelago_radius(2)
            .with_island_count(0)
            .with_cliff_count(0)
            .with_rock_count(0);
        let mut sea = empty_sea(2);
        let result = place_everything_and_treasure(0, &params, &mut sea);
        assert_eq!(result, Ok(Cell { q: 0, r: 0 }));
    }

    /// With radius 2 the cliff takes the only free cell, so the treasure does not fit.
    #[test]
    fn radius_2_cant_place_the_treasure_after_a_cliff() {
        let params = Params::default()
            .with_archipelago_radius(2)
            .with_island_count(0)
            .with_cliff_count(1)
            .with_rock_count(0);
        let mut sea = empty_sea(2);
        let result = place_everything_and_treasure(0, &params, &mut sea);
        assert_eq!(
            result,
            Err(GenError::CantPlace {
                item: GenErrItem::Treasure
            })
        );
    }

    /// `next_to_cliff` finds a cell touching a cliff and ignores a cell far from it.
    #[test]
    fn cell_next_to_a_cliff_is_found() {
        let mut sea = empty_sea(3);
        sea.insert(Cell { q: 1, r: 0 }, Terrain::Cliff);
        // the origin touches the cliff but a cell on the other side doesn't
        assert!(next_to_cliff(&sea, Cell { q: 0, r: 0 }));
        assert!(!next_to_cliff(&sea, Cell { q: -2, r: 0 }));
    }

    /// With default params over a few seeds: the treasure is on clear water,
    /// not forbidden and not next to land.
    #[test]
    fn treasure_follows_the_rules() {
        let params = Params::default();
        // generates some test worlds
        for seed in 0..10 {
            let mut sea = empty_sea(params.archipelago_radius);
            let forbidden = forbidden_cells(&sea, params.archipelago_radius);
            let treasure = place_everything_and_treasure(seed, &params, &mut sea).unwrap();

            // checks that the treasure is on clear water
            assert_eq!(sea.get(&treasure), Some(&Terrain::Clear));
            // checks that the treasure is not a corner or next to one
            assert!(!forbidden.contains(&treasure));
            // checks that the treasure is not next to land
            for neighbour in treasure.neighbours() {
                assert!(!matches!(
                    sea.get(&neighbour),
                    Some(Terrain::Island(_) | Terrain::Cliff)
                ));
            }
        }
    }

    /// The same seed chooses the same treasure cell.
    #[test]
    fn place_treasure_is_deterministic() {
        let params = Params::default();
        let mut sea_a = empty_sea(params.archipelago_radius);
        let mut sea_b = empty_sea(params.archipelago_radius);
        let result_a = place_everything_and_treasure(7, &params, &mut sea_a);
        let result_b = place_everything_and_treasure(7, &params, &mut sea_b);
        assert_eq!(result_a, result_b);
    }
}

/// Tests for the clues.
mod clues {
    use super::*;

    /// Helper: builds a whole sea and returns the treasure and the clues.
    ///
    /// # Panics
    ///
    /// Panics if one of the placing steps fails for this seed and params.
    fn world_with_clues(seed: Seed, params: &Params) -> (Cell, Vec<Clue>) {
        let mut sea = empty_sea(params.archipelago_radius);
        let forbidden = forbidden_cells(&sea, params.archipelago_radius);
        let mut generator = ChaCha12Rng::seed_from_u64(seed);
        let islands = place_islands(&mut generator, params, &mut sea, &forbidden).unwrap();
        place_cliffs(&mut generator, params, &mut sea, &forbidden).unwrap();
        place_rocks(&mut generator, params, &mut sea, &forbidden).unwrap();
        let treasure = place_treasure(&mut generator, &sea, &forbidden).unwrap();
        let clues = make_clues(&mut generator, &sea, &islands, treasure);
        (treasure, clues)
    }

    /// A `Within` clue is true on the treasure.
    #[test]
    fn within_clue_holds_on_the_treasure() {
        let treasure = Cell { q: 2, r: -1 };
        let clue = within_clue(Cell { q: -3, r: 1 }, treasure);
        assert!(clue.holds(treasure));
    }

    /// A `Beyond` clue is true on the treasure.
    #[test]
    fn beyond_clue_holds_on_the_treasure() {
        let treasure = Cell { q: 2, r: -1 };
        let clue = beyond_clue(Cell { q: -3, r: 1 }, treasure).unwrap();
        assert!(clue.holds(treasure));
    }

    /// There is no `Beyond` clue centred on the treasure itself.
    #[test]
    fn beyond_clue_on_the_treasure_is_none() {
        let treasure = Cell { q: 2, r: -1 };
        assert_eq!(beyond_clue(treasure, treasure), None);
    }

    /// There are 6 `HalfPlane` clues and they are all true on the treasure.
    #[test]
    fn half_plane_clues_are_six_and_all_hold() {
        let treasure = Cell { q: 2, r: -1 };
        let clues = half_plane_clues(treasure);
        assert_eq!(clues.len(), 6);
        for clue in clues {
            assert!(clue.holds(treasure));
        }
    }

    /// A `Nearer` clue always puts the cell nearer to the treasure as `a`.
    #[test]
    fn nearer_clue_puts_the_nearest_cell_first() {
        let treasure = Cell { q: 0, r: 0 };
        let near = Cell { q: 1, r: 0 };
        let far = Cell { q: 3, r: 0 };
        // same clue whatever the order of the two cells
        assert_eq!(nearer_clue(near, far, treasure), Some(Clue::Nearer { a: near, b: far }));
        assert_eq!(nearer_clue(far, near, treasure), Some(Clue::Nearer { a: near, b: far }));
    }

    /// There is no `Nearer` clue when both cells are at the same distance.
    #[test]
    fn nearer_clue_with_a_tie_is_none() {
        let treasure = Cell { q: 0, r: 0 };
        // both at distance 2
        assert_eq!(nearer_clue(Cell { q: 2, r: 0 }, Cell { q: -2, r: 0 }, treasure), None);
    }

    /// With default params over a few seeds: one clue per island, and every clue is true.
    #[test]
    fn every_island_gets_one_true_clue() {
        let params = Params::default();
        for seed in 0..10 {
            let (treasure, clues) = world_with_clues(seed, &params);
            assert_eq!(clues.len(), usize::from(params.island_count));
            for clue in clues {
                assert!(clue.holds(treasure));
            }
        }
    }

    /// With default params over a few seeds: no two islands get the same clue.
    #[test]
    fn no_clue_is_given_twice() {
        let params = Params::default();
        for seed in 0..10 {
            let (_, clues) = world_with_clues(seed, &params);
            for first_index in 0..clues.len() {
                for second_index in (first_index + 1)..clues.len() {
                    assert_ne!(clues[first_index], clues[second_index]);
                }
            }
        }
    }

    /// No islands means no clues.
    #[test]
    fn zero_islands_means_zero_clues() {
        let params = Params::default().with_island_count(0);
        let (_, clues) = world_with_clues(0, &params);
        assert_eq!(clues, Vec::new());
    }

    /// The same seed gives the same treasure and the same clues.
    #[test]
    fn make_clues_is_deterministic() {
        let params = Params::default();
        assert_eq!(world_with_clues(7, &params), world_with_clues(7, &params));
    }
}

/// Tests for the solvability check and for the whole `generate`.
mod solvability {
    use super::*;

    /// With no clues every water cell is still possible, so it is not solvable.
    #[test]
    fn no_clues_is_not_solvable() {
        let sea = empty_sea(2);
        assert!(!is_solvable(&sea, Cell { q: 0, r: 0 }, &[]));
    }

    /// A clue that leaves only the treasure cell makes it solvable.
    #[test]
    fn a_clue_that_leaves_only_the_treasure_is_solvable() {
        let sea = empty_sea(2);
        let treasure = Cell { q: 0, r: 0 };
        // a disc of radius 0 around the treasure is the treasure itself
        let clue = Clue::Within {
            centre: treasure,
            radius: 0,
        };
        assert!(is_solvable(&sea, treasure, &[clue]));
    }

    /// With default params over a few seeds `generate` gives a world with one island
    /// per `island_count` and every island clue true.
    #[test]
    fn default_params_give_a_world() {
        let params = Params::default();
        for seed in 0..5 {
            let world = generate(seed, &params).unwrap();
            assert_eq!(world.islands.len(), usize::from(params.island_count));
            // every island clue is true for the treasure
            for island in &world.islands {
                assert!(island.clue.holds(world.treasure));
            }
        }
    }

    /// Without islands there are no clues, so every seed gives an unsolvable world.
    #[test]
    fn zero_islands_is_unsolvable() {
        let params = Params::default()
            .with_archipelago_radius(10)
            .with_vision_range(1)
            .with_island_count(0)
            .with_cliff_count(0)
            .with_rock_count(0);
        assert_eq!(generate(0, &params).unwrap_err(), GenError::Unsolvable);
    }

    /// With radius 1 every cell is forbidden, so every seed has no cell for the treasure.
    #[test]
    fn radius_1_has_no_room_for_the_treasure() {
        let params = Params::default()
            .with_archipelago_radius(1)
            .with_vision_range(0)
            .with_island_count(0)
            .with_cliff_count(0)
            .with_rock_count(0);
        assert_eq!(
            generate(0, &params).unwrap_err(),
            GenError::CantPlace {
                item: GenErrItem::Treasure
            }
        );
    }

    /// The same seed and params always give the same world.
    #[test]
    fn generate_is_deterministic() {
        let params = Params::default();
        // World can't be compared directly, so we compare how it is printed
        let world_a = format!("{:?}", generate(3, &params));
        let world_b = format!("{:?}", generate(3, &params));
        assert_eq!(world_a, world_b);
    }

    /// with the default sea islands are 1 to 3 cells
    #[test]
    fn islands_are_small_on_default_sea() {
        for seed in 0..20 {
            let world = generate(seed, &Params::default()).unwrap();
            for island in &world.islands {
                assert!((1..=3).contains(&island.footprint.len()));
            }
        }
    }

    /// with radius 40 islands are at most 10 cells
    #[test]
    fn islands_are_bigger_on_big_sea() {
        let params = Params::default().with_archipelago_radius(40);
        for seed in 0..5 {
            let world = generate(seed, &params).unwrap();
            for island in &world.islands {
                assert!((1..=10).contains(&island.footprint.len()));
            }
        }
    }

    /// radius 40 has to be generated in less than 1 second
    #[test]
    fn radius_40_is_fast() {
        let params = Params::default().with_archipelago_radius(40);
        let start = std::time::Instant::now();
        generate(0, &params).unwrap();
        assert!(start.elapsed().as_secs_f64() < 1.0);
    }
}
