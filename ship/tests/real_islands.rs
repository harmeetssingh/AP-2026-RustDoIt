//! Our ship against the group's real islands: the test bench
//! with `TestSea::with_real_islands`, so the islands play policies we did not write.
//!
//! If a test fails because a real island does something the ship does not handle, open
//! an issue in the group's repository with the seed and the actions: the fix belongs to
//! the owner of the ship file involved.

mod bench;

use bench::{Match, MatchResult, TestSea, admissible};
use common::geometry::{Cell, Map};
use common::islandtrait::island::{Island, IslandInit};
use common::shared::{Round, ShipId};
use common::views::Rejection;
use rustdoit_majheaale_huss::Huss;
use rustdoit_majheaale_pu::Pu;
use rustdoit_tommasocattelan_granny::Granny;
use rustdoit_tommasocattelan_mother_in_law::MotherInLaw;
use rustodit_lucarchive_island1::MesianoIsland;

/// The round limit of every match.
const LONG: Round = 200;

/// How many real island types [`real_islands`] cycles through.
const KINDS: usize = 5;

/// The group's real islands for `sea`, one per `TestIsland` and in turn Huss, Pu,
/// Mesiano, Granny and Mother-in-law. Each one gets the clue of the island it replaces
/// and its own seed, derived from `seed`.
fn real_islands(sea: &TestSea, seed: u64) -> Vec<Box<dyn Island>> {
    sea.islands
        .iter()
        .enumerate()
        .map(|(k, island)| {
            let init = IslandInit {
                clue: island.clue,
                seed: seed.wrapping_mul(31).wrapping_add(k as u64),
                params: sea.params,
            };
            let real: Box<dyn Island> = match k % KINDS {
                0 => Box::new(Huss::new(init)),
                1 => Box::new(Pu::new(init)),
                2 => Box::new(MesianoIsland::new(init)),
                3 => Box::new(Granny::new(init)),
                _ => Box::new(MotherInLaw::new(init)),
            };
            real
        })
        .collect()
}

/// `TestSea::simple(seed)` with the real islands of the group.
fn real_sea(seed: u64) -> TestSea {
    let sea = TestSea::simple(seed);
    let islands = real_islands(&sea, seed);
    sea.with_real_islands(islands)
}

/// The first cell, in a fixed order, at exactly `distance` from the nearest cell of the
/// first island where a still ship may stand: water, not the treasure, not our start.
fn water_near_an_island(sea: &TestSea, distance: u32) -> Option<Cell> {
    let start = Match::new(sea.clone()).position;
    let island = &sea.islands.first()?.cells;
    sea.map
        .water_cells()
        .filter(|c| island.iter().map(|f| f.distance(*c)).min() == Some(distance))
        .find(|c| admissible(&sea.map, *c) && *c != sea.treasure && *c != start)
}

/// Asserts that our ship wins within [`LONG`] rounds and on time. A wrong `Declare` is
/// allowed: with 2 or 3 candidates the Digger digs, and digging is declaring.
fn assert_wins(result: &MatchResult, seed: u64) {
    assert!(result.won, "seed {seed}: no win within {LONG} rounds");
    assert_eq!(result.late, 0, "seed {seed}: late rounds");
}

#[test]
fn real_islands_many_seas() {
    for seed in 1..=10 {
        let result = real_sea(seed).play(LONG);
        println!("seed {seed}: {} rounds, won {}", result.round, result.won);
        assert_wins(&result, seed);
    }
}

#[test]
fn real_islands_no_wasted_rejections() {
    for seed in 1..=10 {
        let result = real_sea(seed).play(LONG);
        // Rejections the Guard should always have stopped.
        let wasted: Vec<_> = result
            .refusals
            .iter()
            .filter(|(_, r)| {
                matches!(
                    r,
                    Rejection::AgainstTheWind | Rejection::NotANeighbour | Rejection::NotMoored
                )
            })
            .collect();
        assert!(wasted.is_empty(), "seed {seed}: {wasted:?}");
    }
}

#[test]
fn real_islands_deterministic() {
    for seed in 1..=10 {
        let first = real_sea(seed).play(LONG);
        let second = real_sea(seed).play(LONG);
        assert_eq!(first.actions, second.actions, "seed {seed}: two runs, two behaviours");
    }
}

#[test]
fn real_islands_with_a_rival() {
    for seed in 1..=10 {
        let mut sea = TestSea::simple(seed);
        let rival = water_near_an_island(&sea, 2).expect("water 2 cells from an island");
        sea.other_ships.push((ShipId(1), rival));
        let islands = real_islands(&sea, seed);
        let result = sea.with_real_islands(islands).play(LONG);
        assert_wins(&result, seed);
    }
}

#[test]
fn helpers_build_one_real_island_per_test_island() {
    let sea = TestSea::simple(1);
    assert_eq!(real_islands(&sea, 1).len(), sea.islands.len());
    let near = water_near_an_island(&sea, 2).expect("water 2 cells from an island");
    let island = &sea.islands[0].cells;
    assert_eq!(island.iter().map(|c| c.distance(near)).min(), Some(2));
}
