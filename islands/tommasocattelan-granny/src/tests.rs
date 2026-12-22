use common::clues::{Axis, Bound};
use common::geometry::Cell;
use common::islandtrait::island::{Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse};
use common::islandtrait::types::{Clue, Params, Round, ShipId};

use crate::Granny;

fn sample_clue() -> Clue {
    Clue::Within {
        centre: Cell { q: 2, r: -1 },
        radius: 3,
    }
}

fn all_clues() -> Vec<Clue> {
    vec![
        sample_clue(),
        Clue::Beyond {
            centre: Cell { q: -1, r: 2 },
            radius: 4,
        },
        Clue::HalfPlane {
            axis: Axis::Q,
            bound: Bound::AtLeast(2),
        },
        Clue::Nearer {
            a: Cell { q: 0, r: 0 },
            b: Cell { q: 2, r: 0 },
        },
    ]
}

fn new_granny(clue: Clue) -> Granny {
    Granny::new(IslandInit {
        clue,
        seed: 1,
        params: Params::default(),
    })
}

fn advance(granny: &mut Granny, round: &mut Round, n: u32) {
    for _ in 0..n {
        *round += 1;
        granny.round_advance(*round);
    }
}

fn contains(hint: Clue, real: Clue) -> bool {
    Cell { q: 0, r: 0 }
        .disc(Params::default().archipelago_radius)
        .all(|cell| !real.holds(cell) || hint.holds(cell))
}

#[test]
fn unmoored_ship_is_refused() {
    let mut granny = new_granny(sample_clue());
    assert_eq!(granny.ask_clue(ShipId(1)), IslandResponse::Refused);
}

#[test]
fn full_clue_given_after_waiting() {
    for clue in all_clues() {
        let mut granny = new_granny(clue);
        let ship = ShipId(1);
        let mut round = 1;

        granny.moor(ship);
        advance(&mut granny, &mut round, 10);

        assert_eq!(granny.ask_clue(ship), IslandResponse::Respond(clue));
        assert_eq!(granny.ask_clue(ship), IslandResponse::NothingMore);
        assert_eq!(granny.remaining_wait(ship), None);
        assert!(!granny.has_more_to_offer(ship));
    }
}

#[test]
fn hints_narrow_monotonically() {
    for clue in all_clues() {
        let mut granny = new_granny(clue);
        let ship = ShipId(1);
        let mut round = 1;
        let mut prev_hint: Option<Clue> = None;

        granny.moor(ship);

        for _ in 0..10 {
            if let IslandResponse::Respond(hint) = granny.ask_clue(ship) {
                assert_ne!(hint, clue);
                assert!(contains(hint, clue));
                if let Some(prev) = prev_hint {
                    assert!(contains(prev, hint));
                }
                prev_hint = Some(hint);
            }
            advance(&mut granny, &mut round, 1);
        }

        assert_eq!(granny.ask_clue(ship), IslandResponse::Respond(clue));
    }
}

#[test]
fn progress_pauses_while_unmoored() {
    let clue = sample_clue();
    let mut granny = new_granny(clue);
    let ship = ShipId(1);
    let mut round = 1;

    granny.moor(ship);
    advance(&mut granny, &mut round, 4);

    // Wait timer should freeze once the ship leaves berth.
    granny.leave_berth(ship);
    advance(&mut granny, &mut round, 20);
    assert_eq!(granny.remaining_wait(ship), Some(6));

    granny.moor(ship);
    assert_eq!(granny.remaining_wait(ship), Some(6));
    advance(&mut granny, &mut round, 6);
    assert_eq!(granny.ask_clue(ship), IslandResponse::Respond(clue));
}

#[test]
fn remaining_wait_counts_down() {
    let mut granny = new_granny(all_clues()[3]);
    let ship = ShipId(1);
    let mut round = 1;

    assert_eq!(granny.remaining_wait(ship), Some(10));
    granny.moor(ship);

    for left in (1..=10).rev() {
        assert_eq!(granny.remaining_wait(ship), Some(left));
        advance(&mut granny, &mut round, 1);
    }
    assert_eq!(granny.remaining_wait(ship), Some(0));
}

#[test]
fn at_most_six_ships_can_moor() {
    let mut granny = new_granny(sample_clue());

    for id in 0..6 {
        assert_eq!(granny.can_moor(ShipId(id)), MoorResponse::Accepted);
        granny.moor(ShipId(id));
    }

    assert_eq!(granny.can_moor(ShipId(6)), MoorResponse::NoBerth);
    assert_eq!(granny.can_moor(ShipId(0)), MoorResponse::Accepted);
}

#[test]
fn hull_repair_allowed_once_per_story() {
    let mut granny = new_granny(sample_clue());
    let ship = ShipId(1);
    let mut round = 1;

    assert_eq!(granny.repair_hull(ship), OptionalServiceResponse::Accepted(1));
    advance(&mut granny, &mut round, 9);
    assert_eq!(granny.repair_hull(ship), OptionalServiceResponse::Refused);

    advance(&mut granny, &mut round, 1);
    assert_eq!(granny.repair_hull(ship), OptionalServiceResponse::Accepted(1));
    assert_eq!(granny.repair_hull(ShipId(2)), OptionalServiceResponse::Accepted(1));
}

#[test]
fn round_cap_of_one_still_requires_wait() {
    let mut granny = Granny::new(IslandInit {
        clue: sample_clue(),
        seed: 1,
        params: Params::default().with_round_cap(1),
    });

    granny.moor(ShipId(1));
    assert_eq!(granny.remaining_wait(ShipId(1)), Some(1));
}
