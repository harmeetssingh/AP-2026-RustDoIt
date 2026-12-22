//! Tests of PU, the moody Island: every rule of the house and the WG contract.

use std::collections::BTreeMap;

use common::clues::{Axis, Bound};
use common::geometry::Cell;
use common::islandtrait::island::{Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse};
use common::islandtrait::types::{Clue, Params, Round, ShipId};
use proptest::prelude::*;
use rustdoit_gill_islands::pu::{
    BERTHS, HISTORY_VISITS, MAX_PAUSE, MIN_PAUSE, Mood, Pu, REPAIR_POINTS, REPAIR_VISITS, ROUNDS_PER_LEVEL, START_LEVEL,
};

const RADIUS: u32 = 12;

fn within() -> Clue {
    Clue::Within {
        centre: Cell { q: 2, r: -1 },
        radius: 3,
    }
}

fn all_clues() -> Vec<Clue> {
    vec![
        within(),
        Clue::Beyond {
            centre: Cell { q: 0, r: 0 },
            radius: 5,
        },
        Clue::HalfPlane {
            axis: Axis::Q,
            bound: Bound::AtLeast(2),
        },
        Clue::Nearer {
            a: Cell { q: 1, r: 0 },
            b: Cell { q: 2, r: 0 },
        },
        // Near the edge: most weakenings of `b` leave the map.
        Clue::Nearer {
            a: Cell { q: 9, r: 0 },
            b: Cell { q: 11, r: 0 },
        },
    ]
}

fn pu_with(clue: Clue, seed: u64) -> Pu {
    Pu::new(IslandInit {
        clue,
        seed,
        params: Params::default().with_archipelago_radius(RADIUS),
    })
}

fn pu(seed: u64) -> Pu {
    pu_with(within(), seed)
}

/// Same variant, and holds wherever the original holds.
fn is_valid_weakening(original: Clue, given: Clue) -> bool {
    std::mem::discriminant(&original) == std::mem::discriminant(&given)
        && Cell { q: 0, r: 0 }
            .disc(RADIUS)
            .all(|c| !original.holds(c) || given.holds(c))
}

/// A tiny game clock that also calls `round_advance`.
struct Clock(Round);

impl Clock {
    fn tick(&mut self, island: &mut Pu) {
        self.0 += 1;
        island.round_advance(self.0);
    }
    fn ticks(&mut self, island: &mut Pu, n: u32) {
        for _ in 0..n {
            self.tick(island);
        }
    }
}

/// Moors `ship` (waiting out any pause), asks, waits as told, and returns the Clue.
fn one_visit(island: &mut Pu, clock: &mut Clock, ship: ShipId) -> IslandResponse {
    while island.can_moor(ship) != MoorResponse::Accepted {
        clock.tick(island);
    }
    island.moor(ship);
    loop {
        match island.ask_clue(ship) {
            IslandResponse::Wait(n) => clock.ticks(island, n),
            other => return other,
        }
    }
}

// --- Berths and pauses ------------------------------------------------------

#[test]
fn two_berths_then_no_berth() {
    let mut p = pu(1);
    for s in 0..BERTHS {
        let s = ShipId(u8::try_from(s).unwrap());
        assert_eq!(p.can_moor(s), MoorResponse::Accepted);
        p.moor(s);
    }
    assert_eq!(p.can_moor(ShipId(5)), MoorResponse::NoBerth);
    p.moor(ShipId(5));
    assert!(!p.is_moored(ShipId(5)), "a refused Ship is not registered");
    assert_eq!(p.can_moor(ShipId(0)), MoorResponse::Accepted, "already moored");
}

#[test]
fn back_too_soon_is_refused_for_two_to_four_rounds() {
    for seed in 0..50 {
        let mut p = pu(seed);
        let mut clock = Clock(1);
        p.moor(ShipId(1));
        p.leave_berth(ShipId(1));
        let mut refused = 0;
        while p.can_moor(ShipId(1)) == MoorResponse::Refused {
            refused += 1;
            clock.tick(&mut p);
        }
        assert!(
            (MIN_PAUSE..=MAX_PAUSE).contains(&refused),
            "seed {seed}: pause {refused}"
        );
        assert_eq!(p.can_moor(ShipId(1)), MoorResponse::Accepted);
    }
}

#[test]
fn can_moor_does_not_change_anything() {
    let mut a = pu(9);
    let mut b = pu(9);
    a.moor(ShipId(0));
    b.moor(ShipId(0));
    for _ in 0..20 {
        let _ = a.can_moor(ShipId(3));
        let _ = a.can_moor(ShipId(0));
    }
    assert_eq!(a.ask_clue(ShipId(0)), b.ask_clue(ShipId(0)));
    a.leave_berth(ShipId(0));
    b.leave_berth(ShipId(0));
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

// --- Waits and mood ---------------------------------------------------------

#[test]
fn a_request_waits_as_the_mood_says_and_the_wait_never_changes() {
    for seed in 0..50 {
        let mut p = pu(seed);
        let mut clock = Clock(1);
        p.moor(ShipId(2));
        let (lo, hi) = p.mood().wait_range();
        let IslandResponse::Wait(n) = p.ask_clue(ShipId(2)) else {
            panic!("first answer is a wait")
        };
        assert!((lo..=hi).contains(&n) && n >= 1);
        for left in (1..=n).rev() {
            assert_eq!(p.remaining_wait(ShipId(2)), Some(left));
            assert_eq!(
                p.ask_clue(ShipId(2)),
                IslandResponse::Wait(left),
                "same wait whatever the mood"
            );
            clock.tick(&mut p);
        }
        assert_eq!(p.remaining_wait(ShipId(2)), Some(0));
        assert!(matches!(p.ask_clue(ShipId(2)), IslandResponse::Respond(_)));
    }
}

#[test]
fn the_mood_changes_over_the_rounds() {
    let mut p = pu(4);
    let mut clock = Clock(1);
    let mut seen = Vec::new();
    for _ in 0..60 {
        seen.push(p.mood());
        clock.tick(&mut p);
    }
    for m in [Mood::Good, Mood::Normal, Mood::Grumpy] {
        assert!(seen.contains(&m), "{m:?} never seen");
    }
}

#[test]
fn leaving_during_the_wait_starts_again() {
    let mut p = pu(3);
    let mut clock = Clock(1);
    p.moor(ShipId(0));
    let IslandResponse::Wait(_) = p.ask_clue(ShipId(0)) else {
        panic!()
    };
    p.leave_berth(ShipId(0));
    assert_eq!(p.remaining_wait(ShipId(0)), None);
    clock.ticks(&mut p, MAX_PAUSE);
    p.moor(ShipId(0));
    assert_eq!(p.remaining_wait(ShipId(0)), None, "no wait carried over");
    assert!(matches!(p.ask_clue(ShipId(0)), IslandResponse::Wait(_)), "a new wait");
}

// --- The Clue ---------------------------------------------------------------

#[test]
fn one_clue_per_visit() {
    let mut p = pu(5);
    let mut clock = Clock(1);
    assert!(matches!(
        one_visit(&mut p, &mut clock, ShipId(1)),
        IslandResponse::Respond(_)
    ));
    assert_eq!(
        p.ask_clue(ShipId(1)),
        IslandResponse::Refused,
        "must leave and come back"
    );
    p.leave_berth(ShipId(1));
    assert!(matches!(
        one_visit(&mut p, &mut clock, ShipId(1)),
        IslandResponse::Respond(_)
    ));
}

#[test]
fn the_first_clue_is_weakened_and_time_makes_it_the_original() {
    for clue in all_clues() {
        for seed in 0..20 {
            let mut p = pu_with(clue, seed);
            let mut clock = Clock(1);
            let mut last = None;
            let mut got_full = false;
            for _ in 0..20 {
                match one_visit(&mut p, &mut clock, ShipId(0)) {
                    IslandResponse::Respond(c) => {
                        assert!(is_valid_weakening(clue, c), "{clue:?} -> {c:?}");
                        if c == clue {
                            got_full = true;
                        }
                        last = Some(c);
                    }
                    IslandResponse::NothingMore => break,
                    other => panic!("unexpected {other:?}"),
                }
                p.leave_berth(ShipId(0));
            }
            assert!(got_full, "{clue:?}, seed {seed}: never got the original, last {last:?}");
            assert!(!p.has_more_to_offer(ShipId(0)));
            assert!(clock.0 <= 1 + START_LEVEL * ROUNDS_PER_LEVEL + 2 * (MAX_PAUSE + 3));
        }
    }
}

#[test]
fn early_clues_are_strictly_weaker_when_they_can_be() {
    // Within can always be weakened: the first Clue is not the original.
    let mut p = pu(8);
    let mut clock = Clock(1);
    let IslandResponse::Respond(c) = one_visit(&mut p, &mut clock, ShipId(0)) else {
        panic!()
    };
    assert_ne!(c, within());
    assert!(c.is_weaker_than(within()).unwrap());
    assert!(p.has_more_to_offer(ShipId(0)));
    assert_eq!(p.level(ShipId(0)), START_LEVEL);
}

#[test]
fn after_the_original_there_is_nothing_more() {
    let mut p = pu(2);
    let mut clock = Clock(1);
    p.moor(ShipId(4));
    p.leave_berth(ShipId(4));
    clock.ticks(&mut p, START_LEVEL * ROUNDS_PER_LEVEL);
    assert_eq!(
        one_visit(&mut p, &mut clock, ShipId(4)),
        IslandResponse::Respond(within())
    );
    p.leave_berth(ShipId(4));
    assert_eq!(one_visit(&mut p, &mut clock, ShipId(4)), IslandResponse::NothingMore);
}

#[test]
fn not_moored_is_refused_and_nothing_panics() {
    let mut p = pu(0);
    assert_eq!(p.ask_clue(ShipId(3)), IslandResponse::Refused);
    assert_eq!(p.remaining_wait(ShipId(3)), None);
    assert!(p.has_more_to_offer(ShipId(3)));
    p.leave_berth(ShipId(3));
    p.round_advance(u32::MAX);
    assert_eq!(p.repair_hull(ShipId(200)), OptionalServiceResponse::Refused);
    assert_eq!(p.ask_history(ShipId(200)), OptionalServiceResponse::Refused);
}

// --- Services ---------------------------------------------------------------

#[test]
fn repairs_only_for_faithful_customers() {
    let mut p = pu(6);
    let mut clock = Clock(1);
    for visit in 1..=REPAIR_VISITS + 1 {
        while p.can_moor(ShipId(2)) != MoorResponse::Accepted {
            clock.tick(&mut p);
        }
        p.moor(ShipId(2));
        let expected = if visit >= REPAIR_VISITS {
            OptionalServiceResponse::Accepted(REPAIR_POINTS)
        } else {
            OptionalServiceResponse::Refused
        };
        assert_eq!(p.repair_hull(ShipId(2)), expected, "visit {visit}");
        p.leave_berth(ShipId(2));
    }
}

#[test]
fn history_only_for_devoted_customers_and_always_true() {
    let mut p = pu(7);
    let mut clock = Clock(1);
    let mut truth: BTreeMap<ShipId, Vec<Round>> = BTreeMap::new();
    for visit in 1..=HISTORY_VISITS {
        for ship in [ShipId(1), ShipId(3)] {
            while p.can_moor(ship) != MoorResponse::Accepted {
                clock.tick(&mut p);
            }
            p.moor(ship);
            truth.entry(ship).or_default().push(clock.0);
            let answer = p.ask_history(ship);
            if visit < HISTORY_VISITS {
                assert_eq!(answer, OptionalServiceResponse::Refused);
            } else {
                let OptionalServiceResponse::Accepted(h) = answer else {
                    panic!()
                };
                assert!(!h.contains_key(&ship), "never the requester");
                let other = if ship == ShipId(1) { ShipId(3) } else { ShipId(1) };
                assert_eq!(h.get(&other), truth.get(&other), "every visit, true and ascending");
            }
            p.leave_berth(ship);
        }
    }
}

// --- Determinism and robustness ---------------------------------------------

#[derive(Debug, Clone)]
enum Op {
    CanMoor(u8),
    Moor(u8),
    Leave(u8),
    Ask(u8),
    Advance,
    Repair(u8),
    History(u8),
}

fn op() -> impl Strategy<Value = Op> {
    let ship = 0u8..7;
    prop_oneof![
        1 => ship.clone().prop_map(Op::CanMoor),
        1 => ship.clone().prop_map(Op::Moor),
        1 => ship.clone().prop_map(Op::Leave),
        3 => ship.clone().prop_map(Op::Ask),
        3 => Just(Op::Advance),
        1 => ship.clone().prop_map(Op::Repair),
        1 => ship.prop_map(Op::History),
    ]
}

/// Runs `ops` and returns every answer as text.
fn run(clue: Clue, seed: u64, ops: &[Op]) -> Vec<String> {
    let mut p = pu_with(clue, seed);
    let mut round = 1;
    let mut out = Vec::new();
    for o in ops {
        let answer = match *o {
            Op::CanMoor(s) => format!("{:?}", p.can_moor(ShipId(s))),
            Op::Moor(s) => {
                p.moor(ShipId(s));
                format!("{}", p.is_moored(ShipId(s)))
            }
            Op::Leave(s) => {
                p.leave_berth(ShipId(s));
                String::new()
            }
            Op::Ask(s) => format!("{:?}", p.ask_clue(ShipId(s))),
            Op::Advance => {
                round += 1;
                p.round_advance(round);
                String::new()
            }
            Op::Repair(s) => format!("{:?}", p.repair_hull(ShipId(s))),
            Op::History(s) => format!("{:?}", p.ask_history(ShipId(s))),
        };
        out.push(answer);
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Any sequence of calls: no panic, at most two Ships moored, every Clue a
    /// valid weakening, and the same seed gives the same answers.
    #[test]
    fn any_calls_keep_the_contract(seed: u64, k in 0usize..5, ops in prop::collection::vec(op(), 0..200)) {
        let clue = all_clues()[k];
        let mut p = pu_with(clue, seed);
        let mut round = 1;
        for o in &ops {
            match *o {
                Op::CanMoor(s) => { let _ = p.can_moor(ShipId(s)); }
                Op::Moor(s) => p.moor(ShipId(s)),
                Op::Leave(s) => p.leave_berth(ShipId(s)),
                Op::Ask(s) => {
                    let had_more = p.has_more_to_offer(ShipId(s));
                    match p.ask_clue(ShipId(s)) {
                        IslandResponse::Respond(c) => {
                            prop_assert!(had_more);
                            prop_assert!(is_valid_weakening(clue, c));
                            if c == clue { prop_assert!(!p.has_more_to_offer(ShipId(s))); }
                        }
                        IslandResponse::Wait(n) => prop_assert!((1..=3).contains(&n)),
                        _ => {}
                    }
                }
                Op::Advance => { round += 1; p.round_advance(round); }
                Op::Repair(s) => { let _ = p.repair_hull(ShipId(s)); }
                Op::History(s) => {
                    if let OptionalServiceResponse::Accepted(h) = p.ask_history(ShipId(s)) {
                        prop_assert!(!h.contains_key(&ShipId(s)));
                        for v in h.values() { prop_assert!(v.windows(2).all(|w| w[0] <= w[1])); }
                    }
                }
            }
            let moored = (0..7).filter(|&s| p.is_moored(ShipId(s))).count();
            prop_assert!(moored <= BERTHS);
        }
        prop_assert_eq!(run(clue, seed, &ops), run(clue, seed, &ops));
    }
}
