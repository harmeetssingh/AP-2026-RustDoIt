//! The mandatory tests: the three situations of main
//! and the bad seas where v1.0 used to lose. Each one plays our real ship on the.
//!
//! Every test is `#[ignore]` until the ship can play (`bridge::sail`, B1): today our ship
//! does nothing, so it can neither win nor end a match by itself. Remove the `#[ignore]`
//! line by line as the crew lands; the spec expects all of them green at I2.

mod bench;

use bench::{Match, MatchResult, TestSea, admissible};
use common::geometry::{Cell, Map};
use common::shared::{Round, ShipId};

/// The round limit of the long matches.
const LONG: Round = 200;

/// The cell where our ship starts on `sea`.
fn start_of(sea: &TestSea) -> Cell {
    Match::new(sea.clone()).position
}

/// The first cell, in a fixed order, at exactly `distance` from the nearest of `from`
/// that a still ship may stand on: water, not the treasure, not our start and not
/// already taken by another still ship. `None` if there is none.
fn water_at(sea: &TestSea, from: &[Cell], distance: u32) -> Option<Cell> {
    let start = start_of(sea);
    let taken: Vec<Cell> = sea.other_ships.iter().map(|(_, c)| *c).collect();
    sea.map
        .water_cells()
        .filter(|c| from.iter().map(|f| f.distance(*c)).min() == Some(distance))
        .find(|c| admissible(&sea.map, *c) && *c != sea.treasure && *c != start && !taken.contains(c))
}

/// Asserts that our ship wins `sea` within [`LONG`] rounds, on time and with no wrong
/// declaration. `what` names the sea in the failure message.
fn assert_wins(sea: TestSea, what: &str) -> MatchResult {
    let result = sea.play(LONG);
    assert!(result.won, "{what}: no win within {LONG} rounds");
    assert_eq!(result.late, 0, "{what}: late rounds");
    assert_eq!(result.wrong_declarations, 0, "{what}: wrong declarations");
    result
}

// --- main ----------------------------------------------------------------------

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn nobody_writes() {
    for seed in 1..=10 {
        let sea = TestSea::simple(seed);
        assert!(
            sea.other_ships.is_empty() && !sea.lying_mail,
            "simple() must be a quiet sea"
        );
        let result = sea.play(LONG);
        // The match ends by itself, a win or the round limit, and never panics.
        assert!(result.round <= LONG, "seed {seed}: the match went past round {LONG}");
        assert_eq!(result.late, 0, "seed {seed}: late rounds");
    }
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn lies_for_200_rounds() {
    for seed in 1..=10 {
        let honest = TestSea::simple(seed).play(LONG);
        let mut lying = TestSea::simple(seed);
        lying.lying_mail = true;
        let lied_to = lying.play(LONG);
        // Letters never touch T: the same match, action by action.
        assert_eq!(lied_to, honest, "seed {seed}: the lies changed the match");
    }
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn same_behaviour() {
    for seed in 1..=10 {
        let first = TestSea::simple(seed).play(LONG);
        let second = TestSea::simple(seed).play(LONG);
        assert_eq!(first.actions, second.actions, "seed {seed}: two runs, two behaviours");
    }
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn short_deadline() {
    // Built in debug on purpose: `cargo test` without `--release`.
    let mut sea = TestSea::generate(1, 12);
    sea.deadline_ms = 10;
    assert_eq!(sea.play(LONG).late, 0, "late rounds with a 10 ms deadline");
}

// --- Tuning and size -----------------------------------------------------------------

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn many_seas() {
    let mut rounds = Vec::new();
    for seed in 1..=50 {
        let result = assert_wins(TestSea::simple(seed), &format!("seed {seed}"));
        rounds.push(result.round);
    }
    let total: u32 = rounds.iter().sum();
    let max = rounds.iter().max().copied().unwrap_or(0);
    // Printed for the tuning (A6): run with `-- --ignored --nocapture`.
    println!("many_seas: average {:.1} rounds, max {max}", f64::from(total) / 50.0);
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn big_sea() {
    let mut sea = TestSea::generate(1, 40);
    sea.deadline_ms = 500;
    assert_eq!(sea.play(LONG).late, 0, "late rounds on a sea of radius 40");
}

// --- Bad seas ------------------------------------------------------------------------

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn still_ships_as_obstacles() {
    for seed in 1..=10 {
        let mut sea = TestSea::simple(seed);
        let start = start_of(&sea);
        // One on our way out, one next to the treasure.
        let a = water_at(&sea, &[start], 2).expect("water 2 cells from the start");
        sea.other_ships.push((ShipId(1), a));
        let b = water_at(&sea, &[sea.treasure], 1).expect("water next to the treasure");
        sea.other_ships.push((ShipId(2), b));
        assert_wins(sea, &format!("seed {seed}"));
    }
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn weakening_islands() {
    for seed in 1..=10 {
        let sea = TestSea::simple(seed).with_weak_islands(2, 3);
        assert_wins(sea, &format!("seed {seed}"));
    }
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn rival_on_the_treasure() {
    for seed in 1..=10 {
        let mut sea = TestSea::simple(seed);
        sea.other_ships.push((ShipId(1), sea.treasure));
        // We sink it, then declare.
        assert_wins(sea, &format!("seed {seed}"));
    }
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn harmless_rival_near_island() {
    for seed in 1..=10 {
        let mut sea = TestSea::simple(seed);
        for island in &mut sea.islands {
            island.wait = 5;
        }
        // 2 cells from the whole island, not just from one of its cells.
        let island = sea.islands[0].cells.clone();
        let rival = water_at(&sea, &island, 2).expect("water 2 cells from an island");
        // A still ship never shoots: it is harmless by construction.
        sea.other_ships.push((ShipId(1), rival));
        assert_wins(sea, &format!("seed {seed}"));
    }
}

#[test]
#[ignore = "needs the ship's loop: bridge::sail is still empty"]
fn moorings_refused_one_round_in_four() {
    for seed in 1..=10 {
        let sea = TestSea::simple(seed).with_closed_moorings(4);
        assert_wins(sea, &format!("seed {seed}"));
    }
}

// --- Helpers check themselves (these run today) ----------------------------------------

#[test]
fn helpers_find_free_water() {
    for seed in 1..=10 {
        let sea = TestSea::simple(seed);
        let start = start_of(&sea);
        let cell = water_at(&sea, &[start], 2).expect("water 2 cells from the start");
        assert_eq!(start.distance(cell), 2);
        assert!(admissible(&sea.map, cell));
        assert_ne!(cell, sea.treasure);

        let island = &sea.islands[0].cells;
        let near = water_at(&sea, island, 2).expect("water 2 cells from an island");
        assert_eq!(island.iter().map(|c| c.distance(near)).min(), Some(2));

        let mut taken = sea.clone();
        taken.other_ships.push((ShipId(1), cell));
        assert_ne!(
            water_at(&taken, &[start], 2),
            Some(cell),
            "a taken cell is offered again"
        );
    }
}
