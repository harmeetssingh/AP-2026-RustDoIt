//! Tests of Huss, the bureaucratic Island, from the simplest situations to the hardest:
//! 1. first steps (a new Island, one Ship, one dossier);
//! 2. the berth and the office hours;
//! 3. fixed waits and lost dossiers;
//! 4. the Clue, dossier by dossier, for every kind of Clue;
//! 5. repairs and history;
//! 6. odd calls (out of order, extreme values) that must never panic;
//! 7. whole games and property tests against a model of the rules.

use std::collections::{BTreeMap, BTreeSet};

use common::clues::{Axis, Bound};
use common::geometry::Cell;
use common::islandtrait::island::{Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse};
use common::islandtrait::types::{Clue, Params, Round, ShipId};
use proptest::prelude::*;
use rustdoit_gill_islands::huss::{BERTHS, CLOSED_EVERY, Huss, NAME, REPAIR_POINTS, START_LEVEL, WAIT};

const RADIUS: u32 = 12;
/// `max(1, RADIUS / 6)`.
const STEP: u32 = 2;

const A: ShipId = ShipId(0);
const B: ShipId = ShipId(1);
const C: ShipId = ShipId(2);

fn within() -> Clue {
    Clue::Within {
        centre: Cell { q: 2, r: -1 },
        radius: 3,
    }
}

fn huss_full(clue: Clue, seed: u64, radius: u32) -> Huss {
    Huss::new(IslandInit {
        clue,
        seed,
        params: Params::default().with_archipelago_radius(radius),
    })
}

fn huss_with(clue: Clue) -> Huss {
    huss_full(clue, 0, RADIUS)
}

fn huss() -> Huss {
    huss_with(within())
}

/// Same variant, and holds on every cell of the disc where the original holds.
fn valid_weakening(original: Clue, given: Clue, radius: u32) -> bool {
    std::mem::discriminant(&original) == std::mem::discriminant(&given)
        && Cell { q: 0, r: 0 }
            .disc(radius)
            .all(|c| !original.holds(c) || given.holds(c))
}

/// The game clock: every tick calls `round_advance` with the next round.
struct Clock(Round);

impl Clock {
    fn new() -> Self {
        Clock(1)
    }
    fn tick(&mut self, h: &mut Huss) {
        self.0 += 1;
        h.round_advance(self.0);
    }
    fn ticks(&mut self, h: &mut Huss, n: u32) {
        for _ in 0..n {
            self.tick(h);
        }
    }
    /// Ticks until `ship` may moor (office open, berth free), then moors it.
    fn moor(&mut self, h: &mut Huss, ship: ShipId) {
        while h.can_moor(ship) != MoorResponse::Accepted {
            self.tick(h);
        }
        h.moor(ship);
        assert!(h.is_moored(ship));
    }
}

/// One dossier: asks, waits as told, asks again; returns the final answer and
/// the level read just before it.
fn dossier(h: &mut Huss, clock: &mut Clock, ship: ShipId) -> (IslandResponse, u32) {
    loop {
        let level = h.level(ship);
        match h.ask_clue(ship) {
            IslandResponse::Wait(n) => clock.ticks(h, n),
            other => return (other, level),
        }
    }
}

/// One full visit with one dossier: moor, get the answer, leave.
fn visit(h: &mut Huss, clock: &mut Clock, ship: ShipId) -> (IslandResponse, u32) {
    clock.moor(h, ship);
    let out = dossier(h, clock, ship);
    h.leave_berth(ship);
    out
}

/// Advances `h` (and the clock) to round `round`.
fn go_to(h: &mut Huss, clock: &mut Clock, round: Round) {
    while clock.0 < round {
        clock.tick(h);
    }
}

// ===========================================================================
// 1. First steps
// ===========================================================================

#[test]
fn the_name_says_who_she_is() {
    assert!(NAME.contains("Huss"));
    assert!(NAME.contains("Rust Do It"));
}

#[test]
fn the_constants_are_the_agreed_ones() {
    assert_eq!(BERTHS, 1);
    assert_eq!(CLOSED_EVERY, 4);
    assert_eq!(WAIT, 2);
    assert_eq!(START_LEVEL, 3);
    assert_eq!(REPAIR_POINTS, 1);
}

#[test]
fn a_new_island_is_empty_and_open() {
    let h = huss();
    assert!(!h.is_closed(), "round 1 is not a multiple of 4");
    for s in 0..6 {
        let ship = ShipId(s);
        assert!(!h.is_moored(ship));
        assert_eq!(h.visits(ship), 0);
        assert_eq!(h.closed_dossiers(ship), 0);
        assert_eq!(h.level(ship), START_LEVEL);
        assert!(h.has_more_to_offer(ship));
        assert_eq!(h.remaining_wait(ship), None);
        assert_eq!(h.can_moor(ship), MoorResponse::Accepted);
    }
}

#[test]
fn mooring_registers_one_visit() {
    let mut h = huss();
    h.moor(A);
    assert!(h.is_moored(A));
    assert_eq!(h.visits(A), 1);
    assert_eq!(h.can_moor(A), MoorResponse::Accepted, "already moored");
}

#[test]
fn mooring_twice_without_leaving_is_still_one_visit() {
    let mut h = huss();
    h.moor(A);
    h.moor(A);
    assert_eq!(h.visits(A), 1);
}

#[test]
fn there_is_no_wait_before_asking() {
    let mut h = huss();
    h.moor(A);
    assert_eq!(h.remaining_wait(A), None);
}

#[test]
fn a_dossier_takes_exactly_two_rounds() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    assert_eq!(h.ask_clue(A), IslandResponse::Wait(WAIT));
    assert_eq!(h.remaining_wait(A), Some(2));
    clock.tick(&mut h);
    assert_eq!(h.remaining_wait(A), Some(1));
    assert_eq!(h.ask_clue(A), IslandResponse::Wait(1));
    clock.tick(&mut h);
    assert_eq!(h.remaining_wait(A), Some(0));
    assert!(matches!(h.ask_clue(A), IslandResponse::Respond(_)));
    assert_eq!(h.remaining_wait(A), None, "the dossier is closed");
    assert_eq!(h.closed_dossiers(A), 1);
}

#[test]
fn asking_again_in_the_same_round_repeats_the_same_wait() {
    let mut h = huss();
    h.moor(A);
    for _ in 0..10 {
        assert_eq!(h.ask_clue(A), IslandResponse::Wait(WAIT));
    }
}

#[test]
fn a_clone_behaves_exactly_like_the_original() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    let _ = h.ask_clue(A);
    clock.tick(&mut h);
    let mut copy = h.clone();
    for round in 3..30 {
        assert_eq!(h.ask_clue(A), copy.ask_clue(A));
        assert_eq!(h.remaining_wait(A), copy.remaining_wait(A));
        h.round_advance(round);
        copy.round_advance(round);
    }
}

// ===========================================================================
// 2. The berth and the office hours
// ===========================================================================

#[test]
fn one_berth_then_no_berth() {
    let mut h = huss();
    h.moor(A);
    assert_eq!(h.can_moor(B), MoorResponse::NoBerth);
    assert_eq!(h.can_moor(C), MoorResponse::NoBerth);
}

#[test]
fn a_moor_without_a_berth_is_not_registered() {
    let mut h = huss();
    h.moor(A);
    h.moor(B);
    assert!(!h.is_moored(B));
    assert_eq!(h.visits(B), 0);
}

#[test]
fn leaving_frees_the_berth_for_someone_else() {
    let mut h = huss();
    h.moor(A);
    h.leave_berth(A);
    assert_eq!(h.can_moor(B), MoorResponse::Accepted);
    h.moor(B);
    assert!(h.is_moored(B));
    assert_eq!(h.can_moor(A), MoorResponse::NoBerth);
}

#[test]
fn there_is_no_pause_a_ship_may_come_back_at_once() {
    let mut h = huss();
    h.moor(A);
    h.leave_berth(A);
    assert_eq!(h.can_moor(A), MoorResponse::Accepted, "Huss is not PU");
    h.moor(A);
    assert_eq!(h.visits(A), 2);
}

#[test]
fn the_office_is_closed_every_fourth_round() {
    let mut h = huss();
    let mut clock = Clock::new();
    for _ in 0..40 {
        let closed = clock.0.is_multiple_of(CLOSED_EVERY);
        assert_eq!(h.is_closed(), closed, "round {}", clock.0);
        let expected = if closed {
            MoorResponse::Refused
        } else {
            MoorResponse::Accepted
        };
        assert_eq!(h.can_moor(A), expected, "round {}", clock.0);
        clock.tick(&mut h);
    }
}

#[test]
fn a_closed_office_refuses_even_when_the_berth_is_taken() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    go_to(&mut h, &mut clock, 4);
    assert_eq!(h.can_moor(B), MoorResponse::Refused, "closed comes before no berth");
    clock.tick(&mut h);
    assert_eq!(h.can_moor(B), MoorResponse::NoBerth);
}

#[test]
fn a_closed_office_does_not_send_away_a_moored_ship() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    go_to(&mut h, &mut clock, 4);
    assert!(h.is_closed());
    assert!(h.is_moored(A));
    assert_eq!(h.can_moor(A), MoorResponse::Accepted);
}

#[test]
fn dossiers_go_on_while_the_office_is_closed() {
    let mut h = huss();
    let mut clock = Clock::new();
    go_to(&mut h, &mut clock, 3);
    h.moor(A);
    assert_eq!(h.ask_clue(A), IslandResponse::Wait(2));
    clock.tick(&mut h); // round 4: closed
    assert!(h.is_closed());
    assert_eq!(h.ask_clue(A), IslandResponse::Wait(1));
    clock.tick(&mut h); // round 5
    assert!(matches!(h.ask_clue(A), IslandResponse::Respond(_)));
    go_to(&mut h, &mut clock, 8); // closed again
    assert_eq!(
        h.ask_clue(A),
        IslandResponse::Wait(2),
        "a new dossier can start when closed"
    );
}

#[test]
fn a_moor_while_closed_is_not_registered() {
    let mut h = huss();
    let mut clock = Clock::new();
    go_to(&mut h, &mut clock, 4);
    h.moor(A);
    assert!(!h.is_moored(A));
    assert_eq!(h.visits(A), 0);
}

#[test]
fn leaving_while_closed_is_allowed_and_coming_back_must_wait_for_opening() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    go_to(&mut h, &mut clock, 4);
    h.leave_berth(A);
    assert!(!h.is_moored(A));
    assert_eq!(h.can_moor(A), MoorResponse::Refused);
    clock.tick(&mut h);
    assert_eq!(h.can_moor(A), MoorResponse::Accepted);
}

#[test]
fn a_ship_with_the_original_is_refused_for_ever_the_others_are_not() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    for _ in 0..=START_LEVEL {
        let _ = dossier(&mut h, &mut clock, A);
    }
    assert!(!h.has_more_to_offer(A));
    h.leave_berth(A);
    for _ in 0..30 {
        assert_eq!(h.can_moor(A), MoorResponse::Refused, "round {}", clock.0);
        if !h.is_closed() {
            assert_eq!(h.can_moor(B), MoorResponse::Accepted);
        }
        clock.tick(&mut h);
    }
    h.moor(A);
    assert!(!h.is_moored(A), "a refused moor is ignored");
}

#[test]
fn six_ships_take_turns_on_one_berth() {
    let mut h = huss();
    let mut clock = Clock::new();
    for round in 0..60u32 {
        let ship = ShipId(u8::try_from(round % 6).unwrap());
        if h.can_moor(ship) == MoorResponse::Accepted {
            h.moor(ship);
        }
        let moored = (0..6).filter(|&s| h.is_moored(ShipId(s))).count();
        assert!(moored <= BERTHS);
        if h.is_moored(ship) {
            h.leave_berth(ship);
        }
        clock.tick(&mut h);
    }
    for s in 0..6 {
        assert!(h.visits(ShipId(s)) > 0, "ship {s} got its turn");
    }
}

#[test]
fn ship_ids_outside_zero_to_five_work_too() {
    let mut h = huss();
    let mut clock = Clock::new();
    let big = ShipId(u8::MAX);
    let (answer, _) = visit(&mut h, &mut clock, big);
    assert!(matches!(answer, IslandResponse::Respond(_)));
    assert_eq!(h.visits(big), 1);
}

// ===========================================================================
// 3. Fixed waits and lost dossiers
// ===========================================================================

#[test]
fn the_wait_is_the_same_whatever_the_seed() {
    for seed in (0..100).chain([u64::MAX, u64::MAX / 3]) {
        let mut h = huss_full(within(), seed, RADIUS);
        h.moor(A);
        assert_eq!(h.ask_clue(A), IslandResponse::Wait(WAIT), "seed {seed}");
    }
}

#[test]
fn every_dossier_has_the_same_wait() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    for _ in 0..=START_LEVEL {
        assert_eq!(h.ask_clue(A), IslandResponse::Wait(WAIT));
        clock.ticks(&mut h, WAIT);
        assert!(matches!(h.ask_clue(A), IslandResponse::Respond(_)));
    }
}

#[test]
fn leaving_during_the_wait_loses_the_dossier() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    let _ = h.ask_clue(A);
    clock.tick(&mut h);
    h.leave_berth(A);
    assert_eq!(h.remaining_wait(A), None);
    h.moor(A);
    assert_eq!(h.remaining_wait(A), None, "the new visit has no wait yet");
    assert_eq!(h.ask_clue(A), IslandResponse::Wait(WAIT), "start again");
    assert_eq!(h.closed_dossiers(A), 0);
}

#[test]
fn closed_dossiers_stay_closed_after_leaving() {
    let mut h = huss();
    let mut clock = Clock::new();
    let _ = visit(&mut h, &mut clock, A);
    let _ = visit(&mut h, &mut clock, A);
    assert_eq!(h.closed_dossiers(A), 2);
    assert_eq!(h.level(A), START_LEVEL - 2);
}

#[test]
fn the_wait_does_not_run_while_away() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    let _ = h.ask_clue(A);
    h.leave_berth(A);
    clock.ticks(&mut h, 10);
    clock.moor(&mut h, A);
    assert_eq!(h.ask_clue(A), IslandResponse::Wait(WAIT));
}

#[test]
fn the_wait_never_goes_below_zero() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    let _ = h.ask_clue(A);
    clock.ticks(&mut h, 50);
    assert_eq!(h.remaining_wait(A), Some(0));
    assert!(matches!(h.ask_clue(A), IslandResponse::Respond(_)));
}

#[test]
fn one_round_advance_is_one_round_of_waiting_even_if_rounds_jump() {
    let mut h = huss();
    h.moor(A);
    let _ = h.ask_clue(A);
    h.round_advance(1001);
    assert_eq!(h.remaining_wait(A), Some(1));
}

#[test]
fn another_ship_leaving_does_not_touch_my_closed_dossiers() {
    let mut h = huss();
    let mut clock = Clock::new();
    let _ = visit(&mut h, &mut clock, A);
    let _ = visit(&mut h, &mut clock, B);
    h.moor(C);
    h.leave_berth(C);
    assert_eq!(h.closed_dossiers(A), 1);
    assert_eq!(h.closed_dossiers(B), 1);
    assert_eq!(h.closed_dossiers(C), 0);
}

// ===========================================================================
// 4. The Clue, dossier by dossier
// ===========================================================================

#[test]
fn within_grows_by_level_times_step_then_the_original() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    for level in (0..=START_LEVEL).rev() {
        assert_eq!(h.level(A), level);
        let (answer, _) = dossier(&mut h, &mut clock, A);
        assert_eq!(
            answer,
            IslandResponse::Respond(Clue::Within {
                centre: Cell { q: 2, r: -1 },
                radius: 3 + level * STEP,
            }),
            "level {level}"
        );
    }
    assert_eq!(h.ask_clue(A), IslandResponse::NothingMore);
    assert!(!h.has_more_to_offer(A));
}

#[test]
fn one_dossier_per_visit_gives_the_same_sequence_as_many_in_one_visit() {
    let mut many = huss();
    let mut clock = Clock::new();
    clock.moor(&mut many, A);
    let in_one: Vec<_> = (0..=START_LEVEL).map(|_| dossier(&mut many, &mut clock, A).0).collect();

    let mut one = huss();
    let mut clock = Clock::new();
    let per_visit: Vec<_> = (0..=START_LEVEL).map(|_| visit(&mut one, &mut clock, A).0).collect();
    assert_eq!(in_one, per_visit);
}

#[test]
fn time_alone_does_not_improve_the_clue() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    clock.ticks(&mut h, 500);
    assert_eq!(h.level(A), START_LEVEL, "Huss counts dossiers, not rounds");
    let (_, level) = dossier(&mut h, &mut clock, A);
    assert_eq!(level, START_LEVEL);
}

#[test]
fn beyond_shrinks_its_radius_then_the_original() {
    let original = Clue::Beyond {
        centre: Cell { q: 0, r: 0 },
        radius: 7,
    };
    let mut h = huss_with(original);
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    for (level, radius) in [(3, 1), (2, 3), (1, 5), (0, 7)] {
        let (answer, l) = dossier(&mut h, &mut clock, A);
        assert_eq!(l, level);
        assert_eq!(
            answer,
            IslandResponse::Respond(Clue::Beyond {
                centre: Cell { q: 0, r: 0 },
                radius
            })
        );
    }
}

#[test]
fn a_small_beyond_saturates_at_zero() {
    let original = Clue::Beyond {
        centre: Cell { q: 1, r: 1 },
        radius: 2,
    };
    let mut h = huss_with(original);
    let mut clock = Clock::new();
    let (answer, _) = visit(&mut h, &mut clock, A);
    assert_eq!(
        answer,
        IslandResponse::Respond(Clue::Beyond {
            centre: Cell { q: 1, r: 1 },
            radius: 0
        })
    );
}

#[test]
fn half_plane_relaxes_its_bound_on_the_same_axis() {
    for (axis, bound) in [
        (Axis::Q, Bound::AtLeast(2)),
        (Axis::R, Bound::AtMost(-3)),
        (Axis::S, Bound::AtLeast(0)),
    ] {
        let original = Clue::HalfPlane { axis, bound };
        let mut h = huss_with(original);
        let mut clock = Clock::new();
        loop {
            let (answer, level) = visit(&mut h, &mut clock, A);
            match answer {
                IslandResponse::Respond(Clue::HalfPlane { axis: a, bound: b }) => {
                    assert_eq!(a, axis);
                    let shift = i32::try_from(level * STEP).unwrap();
                    let expected = match bound {
                        Bound::AtLeast(n) => Bound::AtLeast(n - shift),
                        Bound::AtMost(n) => Bound::AtMost(n + shift),
                    };
                    assert_eq!(b, expected, "level {level}");
                }
                IslandResponse::NothingMore => break,
                other => panic!("{other:?}"),
            }
            if !h.has_more_to_offer(A) {
                break;
            }
        }
        assert!(!h.has_more_to_offer(A));
    }
}

#[test]
fn nearer_moves_b_away_by_a_factor_of_level_plus_one() {
    let original = Clue::Nearer {
        a: Cell { q: 1, r: 0 },
        b: Cell { q: 2, r: 0 },
    };
    let mut h = huss_with(original);
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    for level in (0..=START_LEVEL).rev() {
        let (answer, l) = dossier(&mut h, &mut clock, A);
        assert_eq!(l, level);
        let factor = if level == 0 { 1 } else { level + 1 };
        assert_eq!(
            answer,
            IslandResponse::Respond(Clue::Nearer {
                a: Cell { q: 1, r: 0 },
                b: Cell {
                    q: 1 + i32::try_from(factor).unwrap(),
                    r: 0
                },
            }),
            "level {level}"
        );
    }
}

#[test]
fn a_nearer_on_the_edge_that_cannot_be_weakened_is_given_whole() {
    let original = Clue::Nearer {
        a: Cell { q: 9, r: 0 },
        b: Cell { q: 12, r: 0 },
    };
    let mut h = huss_with(original);
    let mut clock = Clock::new();
    let (answer, level) = visit(&mut h, &mut clock, A);
    assert_eq!(level, START_LEVEL);
    assert_eq!(
        answer,
        IslandResponse::Respond(original),
        "every weakening leaves the map"
    );
    assert!(!h.has_more_to_offer(A));
    assert_eq!(h.can_moor(A), MoorResponse::Refused, "nothing left to collect");
}

#[test]
fn each_dossier_brings_a_clue_at_least_as_sharp_as_the_last() {
    for clue in [
        within(),
        Clue::Beyond {
            centre: Cell { q: -2, r: 3 },
            radius: 6,
        },
        Clue::HalfPlane {
            axis: Axis::R,
            bound: Bound::AtMost(1),
        },
        Clue::Nearer {
            a: Cell { q: 0, r: 0 },
            b: Cell { q: 1, r: -1 },
        },
    ] {
        let mut h = huss_with(clue);
        let mut clock = Clock::new();
        clock.moor(&mut h, A);
        let mut last: Option<Clue> = None;
        loop {
            match dossier(&mut h, &mut clock, A).0 {
                IslandResponse::Respond(c) => {
                    assert!(valid_weakening(clue, c, RADIUS), "{c:?}");
                    if let Some(prev) = last {
                        assert!(c == prev || prev.is_weaker_than(c).unwrap(), "{prev:?} then {c:?}");
                    }
                    last = Some(c);
                }
                IslandResponse::NothingMore => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(last, Some(clue), "the last Clue is the original");
    }
}

#[test]
fn the_first_clue_is_strictly_weaker_when_it_can_be() {
    let mut h = huss();
    let mut clock = Clock::new();
    let (answer, _) = visit(&mut h, &mut clock, A);
    let IslandResponse::Respond(first) = answer else {
        panic!("{answer:?}");
    };
    assert_ne!(first, within());
    assert!(first.is_weaker_than(within()).unwrap());
}

#[test]
fn a_weakened_clue_still_has_more_to_offer() {
    let mut h = huss();
    let mut clock = Clock::new();
    for _ in 0..START_LEVEL {
        let _ = visit(&mut h, &mut clock, A);
        assert!(h.has_more_to_offer(A));
    }
    let _ = visit(&mut h, &mut clock, A);
    assert!(!h.has_more_to_offer(A));
}

#[test]
fn nothing_more_stays_for_ever_while_moored() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    for _ in 0..=START_LEVEL {
        let _ = dossier(&mut h, &mut clock, A);
    }
    for _ in 0..20 {
        assert_eq!(h.ask_clue(A), IslandResponse::NothingMore);
        assert_eq!(h.remaining_wait(A), None);
        clock.tick(&mut h);
    }
}

#[test]
fn every_ship_has_its_own_dossiers() {
    let mut h = huss();
    let mut clock = Clock::new();
    for _ in 0..=START_LEVEL {
        let _ = visit(&mut h, &mut clock, A);
    }
    assert!(!h.has_more_to_offer(A));
    assert!(h.has_more_to_offer(B));
    assert_eq!(h.level(B), START_LEVEL);
    let (_, level) = visit(&mut h, &mut clock, B);
    assert_eq!(level, START_LEVEL, "B starts from the beginning");
}

#[test]
fn tiny_and_huge_archipelagos_work() {
    for radius in [0, 1, 2, 5, 6, 40] {
        let clue = Clue::Within {
            centre: Cell { q: 0, r: 0 },
            radius: 0,
        };
        let mut h = huss_full(clue, 7, radius);
        let mut clock = Clock::new();
        clock.moor(&mut h, A);
        let mut got = Vec::new();
        loop {
            match dossier(&mut h, &mut clock, A).0 {
                IslandResponse::Respond(c) => {
                    assert!(valid_weakening(clue, c, radius), "radius {radius}: {c:?}");
                    got.push(c);
                }
                IslandResponse::NothingMore => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(got.len(), usize::try_from(START_LEVEL + 1).unwrap(), "radius {radius}");
        assert_eq!(got.last(), Some(&clue));
    }
}

#[test]
fn the_seed_changes_nothing_at_all() {
    let script = |seed: u64| {
        let mut h = huss_full(within(), seed, RADIUS);
        let mut clock = Clock::new();
        let mut trace = Vec::new();
        for _ in 0..3 {
            for s in [A, B, C] {
                trace.push(format!("{:?}", visit(&mut h, &mut clock, s)));
                trace.push(format!("{:?}", h.repair_hull(s)));
                trace.push(format!("{:?}", h.ask_history(s)));
            }
        }
        trace
    };
    let reference = script(0);
    for seed in [1, 42, u64::MAX] {
        assert_eq!(script(seed), reference, "seed {seed}");
    }
}

// ===========================================================================
// 5. Repairs and history
// ===========================================================================

#[test]
fn no_repair_without_a_closed_dossier() {
    let mut h = huss();
    h.moor(A);
    assert_eq!(h.repair_hull(A), OptionalServiceResponse::Refused);
}

#[test]
fn a_closed_dossier_pays_one_repair_at_the_next_mooring() {
    let mut h = huss();
    let mut clock = Clock::new();
    let _ = visit(&mut h, &mut clock, A);
    clock.moor(&mut h, A);
    assert_eq!(h.repair_hull(A), OptionalServiceResponse::Accepted(REPAIR_POINTS));
    h.leave_berth(A);
    clock.moor(&mut h, A);
    assert_eq!(h.repair_hull(A), OptionalServiceResponse::Refused, "already collected");
}

#[test]
fn two_dossiers_in_one_visit_pay_two_repairs_one_per_mooring() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    let _ = dossier(&mut h, &mut clock, A);
    let _ = dossier(&mut h, &mut clock, A);
    h.leave_berth(A);
    for expected in [
        OptionalServiceResponse::Accepted(REPAIR_POINTS),
        OptionalServiceResponse::Accepted(REPAIR_POINTS),
        OptionalServiceResponse::Refused,
    ] {
        clock.moor(&mut h, A);
        assert_eq!(h.repair_hull(A), expected);
        h.leave_berth(A);
    }
}

#[test]
fn a_lost_dossier_pays_nothing() {
    let mut h = huss();
    let mut clock = Clock::new();
    h.moor(A);
    let _ = h.ask_clue(A);
    clock.tick(&mut h);
    h.leave_berth(A);
    clock.moor(&mut h, A);
    assert_eq!(h.repair_hull(A), OptionalServiceResponse::Refused);
}

#[test]
fn a_chart_that_offers_repairs_every_round_gets_one_per_dossier() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    assert_eq!(h.repair_hull(A), OptionalServiceResponse::Refused, "no dossier yet");
    let _ = dossier(&mut h, &mut clock, A);
    assert_eq!(
        h.repair_hull(A),
        OptionalServiceResponse::Accepted(REPAIR_POINTS),
        "collected while still moored"
    );
    for _ in 0..5 {
        clock.tick(&mut h);
        assert_eq!(h.repair_hull(A), OptionalServiceResponse::Refused, "already collected");
    }
}

#[test]
fn no_repair_when_not_moored() {
    let mut h = huss();
    let mut clock = Clock::new();
    let _ = visit(&mut h, &mut clock, A);
    assert_eq!(h.repair_hull(A), OptionalServiceResponse::Refused);
    clock.moor(&mut h, A);
    assert_eq!(
        h.repair_hull(A),
        OptionalServiceResponse::Accepted(REPAIR_POINTS),
        "the refused call did not spend it"
    );
}

#[test]
fn history_starts_exactly_at_the_last_step() {
    let mut h = huss();
    let mut clock = Clock::new();
    let _ = visit(&mut h, &mut clock, B);
    for closed in 0..START_LEVEL {
        clock.moor(&mut h, A);
        assert_eq!(h.closed_dossiers(A), closed);
        assert_eq!(h.ask_history(A), OptionalServiceResponse::Refused, "{closed} dossiers");
        let _ = dossier(&mut h, &mut clock, A);
        h.leave_berth(A);
    }
    clock.moor(&mut h, A);
    assert_eq!(h.level(A), 0, "the next Clue is the original");
    let OptionalServiceResponse::Accepted(map) = h.ask_history(A) else {
        panic!("history refused");
    };
    assert_eq!(map.keys().copied().collect::<Vec<_>>(), vec![B]);
}

#[test]
fn history_without_rivals_is_an_empty_map() {
    let mut h = huss();
    let mut clock = Clock::new();
    clock.moor(&mut h, A);
    for _ in 0..START_LEVEL {
        let _ = dossier(&mut h, &mut clock, A);
    }
    assert_eq!(h.ask_history(A), OptionalServiceResponse::Accepted(BTreeMap::new()));
}

#[test]
fn history_is_true_ascending_and_never_shows_the_requester_or_strangers() {
    let mut h = huss();
    let mut clock = Clock::new();
    let mut truth: BTreeMap<ShipId, Vec<Round>> = BTreeMap::new();
    for _ in 0..3 {
        for s in [B, C] {
            clock.moor(&mut h, s);
            truth.entry(s).or_default().push(clock.0);
            h.leave_berth(s);
            clock.tick(&mut h);
        }
    }
    clock.moor(&mut h, A);
    for _ in 0..START_LEVEL {
        let _ = dossier(&mut h, &mut clock, A);
    }
    h.moor(ShipId(5)); // no berth: not a visit
    let OptionalServiceResponse::Accepted(map) = h.ask_history(A) else {
        panic!("history refused");
    };
    assert_eq!(map, truth);
    assert!(!map.contains_key(&A));
    assert!(!map.contains_key(&ShipId(5)));
    for rounds in map.values() {
        assert!(rounds.windows(2).all(|w| w[0] < w[1]));
    }
}

#[test]
fn services_do_not_change_the_clues() {
    let run = |with_services: bool| {
        let mut h = huss();
        let mut clock = Clock::new();
        let mut out = Vec::new();
        for _ in 0..=START_LEVEL {
            clock.moor(&mut h, A);
            if with_services {
                let _ = h.repair_hull(A);
                let _ = h.ask_history(A);
            }
            out.push(dossier(&mut h, &mut clock, A));
            h.leave_berth(A);
        }
        out
    };
    assert_eq!(run(true), run(false));
}

// ===========================================================================
// 6. Odd calls
// ===========================================================================

#[test]
fn calls_on_a_ship_that_never_came_do_not_panic() {
    let mut h = huss();
    let s = ShipId(u8::MAX);
    assert_eq!(h.ask_clue(s), IslandResponse::Refused);
    assert_eq!(h.remaining_wait(s), None);
    assert_eq!(h.repair_hull(s), OptionalServiceResponse::Refused);
    assert_eq!(h.ask_history(s), OptionalServiceResponse::Refused);
    h.leave_berth(s);
    assert!(!h.is_moored(s));
}

#[test]
fn asking_after_leaving_is_refused() {
    let mut h = huss();
    h.moor(A);
    let _ = h.ask_clue(A);
    h.leave_berth(A);
    assert_eq!(h.ask_clue(A), IslandResponse::Refused);
}

#[test]
fn leaving_twice_is_harmless() {
    let mut h = huss();
    h.moor(A);
    h.leave_berth(A);
    h.leave_berth(A);
    assert!(!h.is_moored(A));
    assert_eq!(h.visits(A), 1);
}

#[test]
fn extreme_rounds_do_not_panic() {
    let mut h = huss();
    h.moor(A);
    let _ = h.ask_clue(A);
    h.round_advance(u32::MAX);
    assert!(!h.is_closed(), "u32::MAX is not a multiple of 4");
    h.round_advance(u32::MAX - 3);
    assert!(h.is_closed());
    h.round_advance(0); // a broken Chart going backwards
    let _ = h.can_moor(B);
    assert!(matches!(h.ask_clue(A), IslandResponse::Respond(_)));
}

#[test]
fn extreme_clues_do_not_panic() {
    for clue in [
        Clue::Within {
            centre: Cell { q: 0, r: 0 },
            radius: u32::MAX,
        },
        Clue::Beyond {
            centre: Cell { q: 0, r: 0 },
            radius: 0,
        },
        Clue::HalfPlane {
            axis: Axis::Q,
            bound: Bound::AtLeast(i32::MIN),
        },
        Clue::HalfPlane {
            axis: Axis::S,
            bound: Bound::AtMost(i32::MAX),
        },
        Clue::Nearer {
            a: Cell { q: 0, r: 0 },
            b: Cell { q: 0, r: 0 },
        },
    ] {
        let mut h = huss_with(clue);
        let mut clock = Clock::new();
        clock.moor(&mut h, A);
        for _ in 0..6 {
            let _ = dossier(&mut h, &mut clock, A);
        }
        assert!(!h.has_more_to_offer(A), "{clue:?}");
    }
}

// ===========================================================================
// 7. Whole games and property tests
// ===========================================================================

fn arb_clue() -> impl Strategy<Value = Clue> {
    let r = i32::try_from(RADIUS).unwrap();
    let cell = (-r..=r, -r..=r)
        .prop_map(|(q, r)| Cell { q, r })
        .prop_filter("inside", |c| c.distance(Cell { q: 0, r: 0 }) <= RADIUS);
    let axis = prop_oneof![Just(Axis::Q), Just(Axis::R), Just(Axis::S)];
    let bound = prop_oneof![(-r..=r).prop_map(Bound::AtLeast), (-r..=r).prop_map(Bound::AtMost)];
    prop_oneof![
        (cell.clone(), 0..RADIUS).prop_map(|(centre, radius)| Clue::Within { centre, radius }),
        (cell.clone(), 0..RADIUS).prop_map(|(centre, radius)| Clue::Beyond { centre, radius }),
        (axis, bound).prop_map(|(axis, bound)| Clue::HalfPlane { axis, bound }),
        (cell.clone(), cell)
            .prop_filter("distinct", |(a, b)| a != b)
            .prop_map(|(a, b)| Clue::Nearer { a, b }),
    ]
}

#[derive(Debug, Clone, Copy)]
enum Op {
    CanMoor(u8),
    Moor(u8),
    Leave(u8),
    Ask(u8),
    Advance,
    Repair(u8),
    History(u8),
}

fn arb_op() -> impl Strategy<Value = Op> {
    let s = 0u8..4;
    prop_oneof![
        1 => s.clone().prop_map(Op::CanMoor),
        2 => s.clone().prop_map(Op::Moor),
        1 => s.clone().prop_map(Op::Leave),
        4 => s.clone().prop_map(Op::Ask),
        3 => Just(Op::Advance),
        1 => s.clone().prop_map(Op::Repair),
        1 => s.prop_map(Op::History),
    ]
}

/// What the rules say about one Ship, written apart from the Island.
#[derive(Default, Clone)]
struct ModelShip {
    visits: Vec<Round>,
    waiting: Option<u32>,
    closed: u32,
    due: u32,
    full: bool,
}

/// The rules of Huss, written again in the simplest way, for the Within clue.
struct Model {
    round: Round,
    moored: BTreeSet<u8>,
    ships: BTreeMap<u8, ModelShip>,
}

impl Model {
    fn new() -> Self {
        Model {
            round: 1,
            moored: BTreeSet::new(),
            ships: BTreeMap::new(),
        }
    }

    fn can_moor(&self, s: u8) -> MoorResponse {
        if self.moored.contains(&s) {
            MoorResponse::Accepted
        } else if self.ships.get(&s).is_some_and(|m| m.full) || self.round.is_multiple_of(4) {
            MoorResponse::Refused
        } else if !self.moored.is_empty() {
            MoorResponse::NoBerth
        } else {
            MoorResponse::Accepted
        }
    }

    fn moor(&mut self, s: u8) {
        if !self.moored.contains(&s) && self.can_moor(s) == MoorResponse::Accepted {
            self.moored.insert(s);
            let m = self.ships.entry(s).or_default();
            m.visits.push(self.round);
            m.waiting = None;
        }
    }

    fn leave(&mut self, s: u8) {
        if self.moored.remove(&s) {
            self.ships.get_mut(&s).unwrap().waiting = None;
        }
    }

    fn ask(&mut self, s: u8) -> IslandResponse {
        if !self.moored.contains(&s) {
            return IslandResponse::Refused;
        }
        let m = self.ships.get_mut(&s).unwrap();
        if m.full {
            return IslandResponse::NothingMore;
        }
        match m.waiting {
            None => {
                m.waiting = Some(2);
                IslandResponse::Wait(2)
            }
            Some(0) => {
                let level = 3u32.saturating_sub(m.closed);
                m.waiting = None;
                m.closed += 1;
                m.due += 1;
                m.full = level == 0;
                IslandResponse::Respond(Clue::Within {
                    centre: Cell { q: 2, r: -1 },
                    radius: 3 + 2 * level,
                })
            }
            Some(n) => IslandResponse::Wait(n),
        }
    }

    fn advance(&mut self) {
        self.round += 1;
        for s in &self.moored {
            if let Some(n) = self.ships.get_mut(s).unwrap().waiting.as_mut() {
                *n = n.saturating_sub(1);
            }
        }
    }

    fn repair(&mut self, s: u8) -> OptionalServiceResponse<u32> {
        match self.ships.get_mut(&s) {
            Some(m) if self.moored.contains(&s) && m.due > 0 => {
                m.due -= 1;
                OptionalServiceResponse::Accepted(1)
            }
            _ => OptionalServiceResponse::Refused,
        }
    }

    fn history(&self, s: u8) -> OptionalServiceResponse<BTreeMap<ShipId, Vec<Round>>> {
        if self.ships.get(&s).map_or(0, |m| m.closed) < 3 {
            return OptionalServiceResponse::Refused;
        }
        OptionalServiceResponse::Accepted(
            self.ships
                .iter()
                .filter(|(t, m)| **t != s && !m.visits.is_empty())
                .map(|(t, m)| (ShipId(*t), m.visits.clone()))
                .collect(),
        )
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// A patient Ship gets the original of any Clue after exactly
    /// `START_LEVEL + 1` dossiers, and every Clue on the way is valid.
    #[test]
    fn the_original_always_arrives(clue in arb_clue(), seed in any::<u64>()) {
        let mut h = huss_full(clue, seed, RADIUS);
        let mut clock = Clock::new();
        clock.moor(&mut h, A);
        let mut dossiers = 0;
        loop {
            match dossier(&mut h, &mut clock, A).0 {
                IslandResponse::Respond(c) => {
                    dossiers += 1;
                    prop_assert!(valid_weakening(clue, c, RADIUS), "{:?}", c);
                    if c == clue {
                        break;
                    }
                }
                other => prop_assert!(false, "{:?}", other),
            }
            prop_assert!(dossiers <= START_LEVEL + 1);
        }
        prop_assert!(!h.has_more_to_offer(A));
        prop_assert_eq!(h.ask_clue(A), IslandResponse::NothingMore);
    }

    /// Every answer of the Island is the answer of the model.
    #[test]
    fn answers_match_the_model(ops in prop::collection::vec(arb_op(), 0..300), seed in any::<u64>()) {
        let mut h = huss_full(within(), seed, RADIUS);
        let mut m = Model::new();
        for op in ops {
            match op {
                Op::CanMoor(s) => prop_assert_eq!(h.can_moor(ShipId(s)), m.can_moor(s)),
                Op::Moor(s) => {
                    h.moor(ShipId(s));
                    m.moor(s);
                }
                Op::Leave(s) => {
                    h.leave_berth(ShipId(s));
                    m.leave(s);
                }
                Op::Ask(s) => prop_assert_eq!(h.ask_clue(ShipId(s)), m.ask(s)),
                Op::Advance => {
                    m.advance();
                    h.round_advance(m.round);
                }
                Op::Repair(s) => prop_assert_eq!(h.repair_hull(ShipId(s)), m.repair(s)),
                Op::History(s) => prop_assert_eq!(h.ask_history(ShipId(s)), m.history(s)),
            }
            for s in 0..4u8 {
                let ship = ShipId(s);
                prop_assert_eq!(h.is_moored(ship), m.moored.contains(&s));
                prop_assert_eq!(h.has_more_to_offer(ship), !m.ships.get(&s).is_some_and(|x| x.full));
                let wait = if m.moored.contains(&s) { m.ships.get(&s).and_then(|x| x.waiting) } else { None };
                prop_assert_eq!(h.remaining_wait(ship), wait);
            }
            prop_assert!(m.moored.len() <= BERTHS);
        }
    }

    /// `can_moor`, `is_moored`, `remaining_wait`, `has_more_to_offer` and the
    /// public getters never change the Island.
    #[test]
    fn read_only_calls_change_nothing(ops in prop::collection::vec(arb_op(), 0..200)) {
        let mut h = huss();
        let mut round = 1;
        for op in ops {
            match op {
                Op::Moor(s) => h.moor(ShipId(s)),
                Op::Leave(s) => h.leave_berth(ShipId(s)),
                Op::Ask(s) => { let _ = h.ask_clue(ShipId(s)); }
                Op::Advance => { round += 1; h.round_advance(round); }
                Op::Repair(s) => { let _ = h.repair_hull(ShipId(s)); }
                Op::History(s) => { let _ = h.ask_history(ShipId(s)); }
                Op::CanMoor(_) => {}
            }
            let before = format!("{h:?}");
            for s in 0..4u8 {
                let ship = ShipId(s);
                let _ = h.can_moor(ship);
                let _ = h.is_moored(ship);
                let _ = h.remaining_wait(ship);
                let _ = h.has_more_to_offer(ship);
                let _ = (h.visits(ship), h.closed_dossiers(ship), h.level(ship), h.is_closed());
            }
            prop_assert_eq!(format!("{h:?}"), before);
        }
    }
}

#[test]
fn a_whole_game_with_six_different_ships() {
    let mut h = huss();
    let mut clock = Clock::new();
    let mut got: BTreeSet<ShipId> = BTreeSet::new();
    for _ in 0..400 {
        for s in 0..6u8 {
            let ship = ShipId(s);
            // Ship 0: patient, stays until the original; 1: one dossier per
            // visit; 2: impatient (leaves at any wait); 3: never asks, leaves
            // every 5 rounds; 4-5: patient but arrive later.
            if s >= 4 && clock.0 < 50 {
                continue;
            }
            if !h.is_moored(ship) {
                if h.can_moor(ship) == MoorResponse::Accepted {
                    h.moor(ship);
                }
                continue;
            }
            if s == 3 {
                if clock.0.is_multiple_of(5) {
                    h.leave_berth(ship);
                }
                continue;
            }
            match h.ask_clue(ship) {
                IslandResponse::Respond(c) => {
                    assert!(valid_weakening(within(), c, RADIUS));
                    if c == within() {
                        got.insert(ship);
                        h.leave_berth(ship);
                    } else if s == 1 {
                        h.leave_berth(ship);
                    }
                }
                IslandResponse::Wait(n) => {
                    assert!(n <= WAIT);
                    if s == 2 {
                        h.leave_berth(ship);
                    }
                }
                IslandResponse::NothingMore => h.leave_berth(ship),
                IslandResponse::Refused => panic!("a moored Ship is never refused a Clue"),
                other => panic!("{other:?}"),
            }
            let moored = (0..6).filter(|&t| h.is_moored(ShipId(t))).count();
            assert!(moored <= BERTHS);
        }
        clock.tick(&mut h);
    }
    assert!(got.contains(&ShipId(0)), "the patient Ship gets the original");
    assert!(!got.contains(&ShipId(2)), "the impatient Ship never closes a dossier");
    assert!(!got.contains(&ShipId(3)), "the Ship that never asks gets nothing");
    for s in got {
        assert_eq!(h.can_moor(s), MoorResponse::Refused);
    }
}
