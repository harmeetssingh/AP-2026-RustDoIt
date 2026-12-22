use common::clues::{Axis, Bound};
use common::geometry::Cell;
use common::islandtrait::island::{Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse};
use common::islandtrait::types::{Clue, Params, Round, ShipId};

use crate::MotherInLaw;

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

fn new_mil(clue: Clue) -> MotherInLaw {
    MotherInLaw::new(IslandInit {
        clue,
        seed: 1,
        params: Params::default(),
    })
}

fn advance(mil: &mut MotherInLaw, round: &mut Round, n: u32) {
    for _ in 0..n {
        *round += 1;
        mil.round_advance(*round);
    }
}

fn contains(hint: Clue, real: Clue) -> bool {
    Cell { q: 0, r: 0 }
        .disc(Params::default().archipelago_radius)
        .all(|cell| !real.holds(cell) || hint.holds(cell))
}

#[test]
fn unmoored_ship_is_refused() {
    let mut mil = new_mil(sample_clue());
    assert_eq!(mil.ask_clue(ShipId(1)), IslandResponse::Refused);
}

#[test]
fn full_clue_given_after_waiting() {
    for clue in all_clues() {
        let mut mil = new_mil(clue);
        let ship = ShipId(1);
        let mut round = 1;

        mil.moor(ship);
        advance(&mut mil, &mut round, 6);

        assert_eq!(mil.ask_clue(ship), IslandResponse::Respond(clue));
        assert_eq!(mil.ask_clue(ship), IslandResponse::NothingMore);
        assert_eq!(mil.remaining_wait(ship), None);
        assert!(!mil.has_more_to_offer(ship));
    }
}

#[test]
fn hints_never_exclude_real_clue() {
    for clue in all_clues() {
        let mut mil = new_mil(clue);
        let ship = ShipId(1);
        let mut round = 1;

        mil.moor(ship);

        for _ in 0..6 {
            if let IslandResponse::Respond(hint) = mil.ask_clue(ship) {
                assert_ne!(hint, clue);
                assert!(contains(hint, clue));
            }
            advance(&mut mil, &mut round, 1);
        }

        assert_eq!(mil.ask_clue(ship), IslandResponse::Respond(clue));
    }
}

#[test]
fn initial_ask_returns_wait() {
    let mut mil = new_mil(sample_clue());
    let ship = ShipId(1);

    mil.moor(ship);
    assert_eq!(mil.ask_clue(ship), IslandResponse::Wait(3));
}

#[test]
fn single_berth_blocks_second_ship() {
    let mut mil = new_mil(sample_clue());
    let (first, second) = (ShipId(1), ShipId(2));
    let mut round = 1;

    mil.moor(first);
    assert_eq!(mil.can_moor(second), MoorResponse::NoBerth);
    assert_eq!(mil.remaining_wait(second), Some(6 + 6));

    advance(&mut mil, &mut round, 6);
    assert_eq!(mil.can_moor(second), MoorResponse::Accepted);
}

#[test]
fn leaving_early_triggers_ban_and_penalty() {
    let mut mil = new_mil(sample_clue());
    let ship = ShipId(1);
    let mut round = 1;

    mil.moor(ship);
    advance(&mut mil, &mut round, 1);
    mil.leave_berth(ship);

    assert_eq!(mil.can_moor(ship), MoorResponse::Refused);
    // 4-round ban + 10-round penalty wait (6 base + 4 anger)
    assert_eq!(mil.remaining_wait(ship), Some(4 + 10));

    advance(&mut mil, &mut round, 4);
    assert_eq!(mil.can_moor(ship), MoorResponse::Accepted);

    mil.moor(ship);
    assert_eq!(mil.ask_history(ship), OptionalServiceResponse::Refused);
    assert_eq!(mil.ask_clue(ship), IslandResponse::Wait(7));
}

#[test]
fn anger_penalty_caps_at_three_levels() {
    let clue = sample_clue();
    let mut mil = new_mil(clue);
    let ship = ShipId(1);
    let mut round = 1;

    for _ in 0..5 {
        mil.moor(ship);
        mil.leave_berth(ship);
        advance(&mut mil, &mut round, 4);
    }

    mil.moor(ship);
    assert_eq!(mil.remaining_wait(ship), Some(6 + 3 * 4));

    advance(&mut mil, &mut round, 18);
    assert_eq!(mil.ask_clue(ship), IslandResponse::Respond(clue));
}

#[test]
fn anger_decays_after_fade_period() {
    let mut mil = new_mil(sample_clue());
    let ship = ShipId(1);
    let mut round = 1;

    mil.moor(ship);
    mil.leave_berth(ship);

    // Advances to round 50, where one anger level fades
    advance(&mut mil, &mut round, 49);
    mil.moor(ship);

    assert_eq!(mil.remaining_wait(ship), Some(6));
    assert!(matches!(mil.ask_history(ship), OptionalServiceResponse::Accepted(_)));
}

#[test]
fn history_reports_other_ships_visits() {
    let mut mil = new_mil(sample_clue());
    let (first, second) = (ShipId(1), ShipId(2));
    let mut round = 1;

    mil.moor(first);
    advance(&mut mil, &mut round, 6);
    assert!(matches!(mil.ask_clue(first), IslandResponse::Respond(_)));
    mil.leave_berth(first);

    advance(&mut mil, &mut round, 2);
    mil.moor(first);
    mil.moor(second);

    let OptionalServiceResponse::Accepted(gossip) = mil.ask_history(second) else {
        panic!("expected history response");
    };

    assert!(!gossip.contains_key(&second));
    assert_eq!(gossip.get(&first), Some(&vec![1, 9]));
}

#[test]
fn satisfied_ship_can_revisit_without_blocking_or_anger() {
    let mut mil = new_mil(sample_clue());
    let (first, second) = (ShipId(1), ShipId(2));
    let mut round = 1;

    mil.moor(first);
    advance(&mut mil, &mut round, 6);
    assert!(matches!(mil.ask_clue(first), IslandResponse::Respond(_)));
    mil.leave_berth(first);

    // Already has the clue, so it doesn't compete for the berth or trigger anger on exit
    mil.moor(second);
    assert_eq!(mil.can_moor(first), MoorResponse::Accepted);

    mil.moor(first);
    mil.leave_berth(first);
    assert_eq!(mil.can_moor(first), MoorResponse::Accepted);
}
